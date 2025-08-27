use axum::{
    routing::get,
    Router,
};
use tower_http::cors::CorsLayer;

use crate::{
    config::AppConfig,
    database::Database,
    handlers::health_handler,
};

pub fn create_router(
    database: Database,
    redis_connection: redis::aio::MultiplexedConnection,
    nats_client: Option<()>,
    config: AppConfig,
) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(
            config
                .cors_allowed_origins
                .iter()
                .map(|origin| origin.parse().unwrap())
                .collect::<Vec<_>>(),
        )
        .allow_methods(tower_http::cors::Any)
        .allow_headers(tower_http::cors::Any);

    // Start with just health endpoint for now
    let app = Router::new()
        .route("/health", get(health_handler))
        .layer(cors)
        .with_state(AppState {
            database,
            redis_connection,
            nats_client,
            config,
        });

    app
}

#[derive(Clone)]
pub struct AppState {
    pub database: Database,
    pub redis_connection: redis::aio::MultiplexedConnection,
    pub nats_client: Option<()>, // Placeholder until NATS is re-enabled
    pub config: AppConfig,
}
