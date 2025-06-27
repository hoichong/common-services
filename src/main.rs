use axum::{
    routing::post,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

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

#[tokio::main]
async fn main() {
    // Build our application with a single route
    let app = Router::new()
        .route("/contact-us", post(contact_us));

    // Run our application
    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    println!("Listening on {}", addr);
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await
        .unwrap();
}

// Handler for the /contact-us POST request
async fn contact_us(Json(payload): Json<ContactForm>) -> Json<ApiResponse> {
    // In a real application, you would process this data:
    // - Save to a database
    // - Send an email
    // - Perform validation
    println!("Received Contact Us submission:");
    println!("  Name: {}", payload.name);
    println!("  Email: {}", payload.email);
    println!("  Message: {}", payload.message);

    // For now, we'll just return a success message
    Json(ApiResponse {
        message: "Contact form submitted successfully!".to_string(),
    })
}
