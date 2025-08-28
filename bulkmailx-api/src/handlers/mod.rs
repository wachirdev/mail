use axum::{
    extract::State,
    Json,
    http::StatusCode,
};
use serde_json::json;

use crate::{
    models::ApiResponse,
    routes::AppState,
};

// Re-export handlers
pub mod auth;
pub mod campaign;
pub mod contact;
pub mod contact_list;
pub mod template;
pub mod organization;
pub mod admin;
pub mod user;

pub async fn health_handler(
    State(state): State<AppState>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    // Check database connection
    let db_health = match state.database.pool.acquire().await {
        Ok(_) => "healthy",
        Err(_) => "unhealthy",
    };

    // Check Redis connection
    let redis_health = match state.redis_connection.ping::<String>().await {
        Ok(_) => "healthy",
        Err(_) => "unhealthy",
    };

    // NATS is disabled for now
    let nats_health = "disabled";

    // Check SMTP connection
    let smtp_health = match state.smtp_service.test_connection().await {
        Ok(_) => "healthy",
        Err(_) => "unhealthy",
    };

    let health_data = json!({
        "status": "ok",
        "timestamp": chrono::Utc::now(),
        "version": env!("CARGO_PKG_VERSION"),
        "services": {
            "database": db_health,
            "redis": redis_health,
            "nats": nats_health,
            "smtp": smtp_health
        }
    });

    Ok(Json(ApiResponse::success(health_data)))
}

#[derive(serde::Deserialize)]
pub struct SmtpTestRequest {
    pub to_email: String,
    pub subject: Option<String>,
    pub content: Option<String>,
}

pub async fn smtp_test_handler(
    State(state): State<AppState>,
    Json(request): Json<SmtpTestRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let subject = request.subject.unwrap_or_else(|| "BulkMailX SMTP Test".to_string());
    let content = request.content.unwrap_or_else(|| "<h1>SMTP Test</h1><p>This is a test email from BulkMailX.</p>".to_string());

    match state.smtp_service.send_email(
        &request.to_email,
        None,
        &subject,
        &content,
        None,
        None,
    ).await {
        Ok(message_id) => {
            let result = json!({
                "message_id": message_id,
                "recipient": request.to_email,
                "status": "sent"
            });
            Ok(Json(ApiResponse::success(result)))
        }
        Err(e) => {
            let error = json!({
                "error": e.to_string(),
                "recipient": request.to_email,
                "status": "failed"
            });
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}
