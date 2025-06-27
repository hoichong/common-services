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

// Define the structure for our Contact Us form data
#[derive(Deserialize, Debug)]
pub struct ContactForm {
    name: String,
    email: String,
    message: String,
}

// Define the structure for our API response
#[derive(Serialize)]
pub struct ApiResponse {
    message: String,
}

// Custom error type for our application
#[derive(Debug)]
enum AppError {
    SqlxError(sqlx::Error),
    // Add other error types as needed
}

// Implement From trait to convert sqlx::Error into AppError
impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        AppError::SqlxError(err)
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

    let database_url = "sqlite://sqlite.db"; // Path to your SQLite database file

    // Connect to the database
    let pool = SqlitePool::connect(database_url).await?;

    // Run database migrations
    // The `migrations` directory should contain your SQL migration files.
    // For example, `migrations/20231027000000_create_contact_forms_table.sql`
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await?;

    // Build our application with a single route and state
    let app = Router::new()
        .route("/contact-us", post(contact_us))
        .with_state(pool); // Pass the database pool as state

    // Run our application
    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    tracing::info!("Listening on {}", addr); // Use tracing for logging
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await?;

    Ok(())
}

// Handler for the /contact-us POST request
async fn contact_us(
    State(pool): State<SqlitePool>, // Extract the database pool from state
    Json(payload): Json<ContactForm>,
) -> Result<Json<ApiResponse>, AppError> { // Return Result for error handling
    // In a real application, you would process this data:
    // - Save to a database
    // - Send an email
    // - Perform validation
    tracing::info!("Received Contact Us submission:");
    tracing::info!("  Name: {}", payload.name);
    tracing::info!("  Email: {}", payload.email);
    tracing::info!("  Message: {}", payload.message);

    // Insert data into the database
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
