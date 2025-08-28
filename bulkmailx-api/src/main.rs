mod config;
mod database;
mod handlers;
mod middleware;
mod models;
mod routes;
mod services;
mod utils;

use std::{net::SocketAddr, sync::Arc};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::{
    config::AppConfig,
    database::Database,
    services::smtp::{SmtpService, SmtpConfig},
    services::queue::QueueService,
    services::contact::ContactService,
    services::campaign::CampaignService,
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

    // Initialize SMTP service
    let smtp_config = SmtpConfig {
        host: std::env::var("SMTP_HOST").unwrap_or_else(|_| "mailhog".to_string()),
        port: std::env::var("SMTP_PORT")
            .unwrap_or_else(|_| "1025".to_string())
            .parse()
            .unwrap_or(1025),
        username: std::env::var("SMTP_USERNAME").ok(), // No auth needed for MailHog
        password: std::env::var("SMTP_PASSWORD").ok(),
        encryption: crate::services::smtp::SmtpEncryption::None, // No encryption for MailHog
        from_email: std::env::var("SMTP_FROM_EMAIL").unwrap_or_else(|_| "noreply@bulkmailx.local".to_string()),
        from_name: std::env::var("SMTP_FROM_NAME").unwrap_or_else(|_| "BulkMailX".to_string()),
    };

    let smtp_service = Arc::new(SmtpService::new(smtp_config)?);
    tracing::info!("SMTP service initialized");

    // Test SMTP connection
    if let Err(e) = smtp_service.test_connection().await {
        tracing::warn!("SMTP connection test failed: {}", e);
    }

    // Initialize queue service (NATS disabled for now)
    let queue_service = Arc::new(QueueService::new(
        None,
        smtp_service.clone(),
        database.clone(),
    ));

    // Start background workers
    if let Err(e) = queue_service.start_workers().await {
        tracing::warn!("Failed to start background workers: {}", e);
    }

    // Initialize contact service
    let contact_service = Arc::new(ContactService::new(database.clone()));
    tracing::info!("Contact service initialized");

    // Initialize campaign service
    let campaign_service = Arc::new(CampaignService::new(database.clone()));
    tracing::info!("Campaign service initialized");

    // Create the application router
    let app = create_router(
        database,
        redis_connection,
        config.clone(),
        smtp_service,
        queue_service,
        contact_service,
        campaign_service,
    );

    // Create the TCP listener
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    tracing::info!("Starting server on {}", addr);

    // Start the server
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .await?;

    Ok(())
}
