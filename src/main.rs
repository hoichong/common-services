use axum::{
    routing::post,
    Json, Router,
    http::StatusCode,
    response::IntoResponse,
    extract::State,
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use sqlx::{sqlite::SqlitePool, migrate::Migrator};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use reqwest; // Added for HTTP requests
use dotenvy; // Added for environment variables

// Define the structure for our Contact Us form data
#[derive(Deserialize, Debug)]
pub struct ContactForm {
    name: String,
    email: String,
    message: String,
    recaptcha_token: String, // Added for reCAPTCHA verification
}

// Define the structure for our API response
#[derive(Serialize)]
pub struct ApiResponse {
    message: String,
}

// Structure to parse Google reCAPTCHA API response
#[derive(Deserialize, Debug)]
struct RecaptchaResponse {
    success: bool,
    #[serde(default)]
    score: f32, // For reCAPTCHA v3
    #[serde(default)]
    #[serde(rename = "error-codes")]
    error_codes: Vec<String>,
}

// Custom error type for our application
#[derive(Debug)]
enum AppError {
    SqlxError(sqlx::Error),
    RecaptchaError(String), // New error for reCAPTCHA failures
    ReqwestError(reqwest::Error), // New error for HTTP client issues
    EnvVarError(std::env::VarError), // New error for missing environment variables
    // Add other error types as needed
}

// Implement From trait to convert sqlx::Error into AppError
impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        AppError::SqlxError(err)
    }
}

// Implement From trait to convert reqwest::Error into AppError
impl From<reqwest::Error> for AppError {
    fn from(err: reqwest::Error) -> Self {
        AppError::ReqwestError(err)
    }
}

// Implement From trait to convert std::env::VarError into AppError
impl From<std::env::VarError> for AppError {
    fn from(err: std::env::VarError) -> Self {
        AppError::EnvVarError(err)
    }
}

// Implement IntoResponse for AppError to convert errors into HTTP responses
impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let (status, error_message) = match self {
            AppError::SqlxError(err) => {
                tracing::error!("SQLx error: {:?}", err); // Log the error using tracing
                (StatusCode::INTERNAL_SERVER_ERROR, "Database error".to_string())
            }
            AppError::RecaptchaError(msg) => {
                tracing::warn!("reCAPTCHA verification failed: {}", msg);
                (StatusCode::BAD_REQUEST, format!("reCAPTCHA verification failed: {}", msg))
            }
            AppError::ReqwestError(err) => {
                tracing::error!("HTTP client error: {:?}", err);
                (StatusCode::INTERNAL_SERVER_ERROR, "Failed to communicate with external service".to_string())
            }
            AppError::EnvVarError(err) => {
                tracing::error!("Environment variable error: {:?}", err);
                (StatusCode::INTERNAL_SERVER_ERROR, "Server configuration error".to_string())
            }
            // Add more error handling cases here
        };

        let body = Json(ApiResponse { message: error_message });
        (status, body).into_response()
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing for logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "contact_us_api=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Load environment variables from .env file
    dotenvy::dotenv().ok();

    let database_url = "sqlite://sqlite.db"; // Path to your SQLite database file

    // Connect to the database
    let pool = SqlitePool::connect(database_url).await?;

    // Run database migrations
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await?;

    // Get reCAPTCHA secret key from environment variables
    let recaptcha_secret = std::env::var("RECAPTCHA_SECRET_KEY")
        .map_err(AppError::EnvVarError)?; // Convert to AppError

    // Build our application with a single route and state
    let app = Router::new()
        .route("/contact-us", post(contact_us))
        .with_state(pool) // Pass the database pool as state
        .with_state(recaptcha_secret); // Pass the reCAPTCHA secret as state

    // Run our application
    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    tracing::info!("Listening on {}", addr); // Use tracing for logging
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await?;

    Ok(())
}

// Helper function to verify reCAPTCHA token with Google
async fn verify_recaptcha(token: &str, secret: &str) -> Result<(), AppError> {
    let client = reqwest::Client::new();
    let response = client.post("https://www.google.com/recaptcha/api/siteverify")
        .form(&[("secret", secret), ("response", token)])
        .send()
        .await?
        .json::<RecaptchaResponse>()
        .await?;

    if response.success {
        // For reCAPTCHA v3, you might want to check the score as well
        // For example, if response.score < 0.5 { return Err(AppError::RecaptchaError("Low score".to_string())); }
        tracing::info!("reCAPTCHA verification successful. Score: {}", response.score);
        Ok(())
    } else {
        let error_msg = if response.error_codes.is_empty() {
            "Unknown reCAPTCHA error".to_string()
        } else {
            format!("Error codes: {:?}", response.error_codes)
        };
        Err(AppError::RecaptchaError(error_msg))
    }
}

// Handler for the /contact-us POST request
async fn contact_us(
    State(pool): State<SqlitePool>, // Extract the database pool from state
    State(recaptcha_secret): State<String>, // Extract the reCAPTCHA secret from state
    Json(payload): Json<ContactForm>,
) -> Result<Json<ApiResponse>, AppError> { // Return Result for error handling
    tracing::info!("Received Contact Us submission:");
    tracing::info!("  Name: {}", payload.name);
    tracing::info!("  Email: {}", payload.email);
    tracing::info!("  Message: {}", payload.message);
    tracing::info!("  reCAPTCHA Token: {}", payload.recaptcha_token);

    // 1. Verify reCAPTCHA token
    verify_recaptcha(&payload.recaptcha_token, &recaptcha_secret).await?;
    tracing::info!("reCAPTCHA verification passed.");

    // 2. Insert data into the database
    sqlx::query!(
        r#"
        INSERT INTO contact_forms (name, email, message)
        VALUES (?, ?, ?)
        "#,
        payload.name,
        payload.email,
        payload.message
    )
    .execute(&pool)
    .await?; // The `?` operator will convert sqlx::Error to AppError and return early on failure

    // For now, we'll just return a success message
    Ok(Json(ApiResponse {
        message: "Contact form submitted successfully!".to_string(),
    }))
}
