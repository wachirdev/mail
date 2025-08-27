mod config;
mod database;
mod handlers;
mod models;
mod routes;
mod utils;

use std::net::SocketAddr;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::{
    config::AppConfig,
    database::Database,
    routes::create_router,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "bulkmailx_api=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("Starting BulkMailX API server...");

    // Load configuration
    let config = AppConfig::load()?;
    tracing::info!("Configuration loaded successfully");

    // Initialize database connection
    let database = Database::connect(&config.database_url).await?;
    tracing::info!("Database connection established");

    // Initialize Redis connection
    let redis_client = redis::Client::open(config.redis_url.as_str())?;
    let redis_connection = redis_client.get_multiplexed_async_connection().await?;
    tracing::info!("Redis connection established");

    // Initialize NATS connection (placeholder for now)
    // TODO: Re-enable when dependency conflicts are resolved
    // let nats_client = async_nats::connect(&config.nats_url).await?;
    // tracing::info!("NATS connection established");
    let nats_client = None; // Placeholder

    // Create the application router
    let app = create_router(database, redis_connection, nats_client, config.clone());

    // Create the TCP listener
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    tracing::info!("Starting server on {}", addr);

    // Start the server
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .await?;

    Ok(())
}