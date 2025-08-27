use axum::{
    extract::State,
    response::Json,
};
use serde_json::json;

use crate::{
    models::ApiResponse,
    routes::AppState,
};

pub async fn health_handler(
    State(state): State<AppState>,
) -> Json<ApiResponse<serde_json::Value>> {
    // Check database connection
    let db_health = match state.database.pool.acquire().await {
        Ok(_) => "healthy",
        Err(_) => "unhealthy",
    };

    // Check Redis connection (simplified for now)
    let redis_health = "healthy"; // TODO: Implement proper Redis health check

    // NATS is disabled for now
    let nats_health = "disabled";

    let health_data = json!({
        "status": "ok",
        "timestamp": chrono::Utc::now(),
        "version": env!("CARGO_PKG_VERSION"),
        "services": {
            "database": db_health,
            "redis": redis_health,
            "nats": nats_health
        }
    });

    Json(ApiResponse::success(health_data))
}
