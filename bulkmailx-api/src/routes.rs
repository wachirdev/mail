use axum::{
    routing::get,
    Router,
    middleware,
};
use tower_http::cors::CorsLayer;

use crate::{
    config::AppConfig,
    database::Database,
    handlers::{
        auth::*,
        campaign::*,
        contact::*,
        contact_list::*,
        template::*,
        organization::*,
        admin::*,
        analytics::*,
        health_handler,
        smtp_test_handler,
        track_open_handler,
        track_click_handler,
        unsubscribe_handler,
    },
    middleware::auth::auth_middleware,
    services::smtp::SmtpService,
    services::queue::QueueService,
    services::contact::ContactService,
    services::campaign::CampaignService,
};
use std::sync::Arc;

pub fn create_router(
    database: Database,
    redis_connection: redis::aio::MultiplexedConnection,
    config: AppConfig,
    smtp_service: Arc<SmtpService>,
    queue_service: Arc<QueueService>,
    contact_service: Arc<ContactService>,
    campaign_service: Arc<CampaignService>,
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

    // Build shared state upfront
    let app_state = AppState {
        database: database.clone(),
        redis_connection: redis_connection.clone(),
        config: config.clone(),
        smtp_service: smtp_service.clone(),
        queue_service: queue_service.clone(),
        contact_service: contact_service.clone(),
        campaign_service: campaign_service.clone(),
    };

    // Public routes
    let public_routes = Router::new()
        .with_state(app_state.clone())
        .route("/health", get(health_handler))
        .route("/auth/login", axum::routing::post(login_handler))
        .route("/auth/register", axum::routing::post(register_handler))
        .route("/smtp/test", axum::routing::post(smtp_test_handler));

    // Protected routes (require JWT)
    let protected_routes = Router::new()
        .with_state(app_state.clone())
        .route("/auth/me", get(me_handler))
        .route("/auth/logout", axum::routing::post(logout_handler))
        // Campaigns
        .route("/campaigns", get(list_campaigns_handler))
        .route("/campaigns", axum::routing::post(create_campaign_handler))
        .route("/campaigns/:id", get(get_campaign_handler))
        .route("/campaigns/:id", axum::routing::put(update_campaign_handler))
        .route("/campaigns/:id", axum::routing::delete(delete_campaign_handler))
        .route("/campaigns/:id/send", axum::routing::post(send_campaign_handler))
        .route("/campaigns/:id/pause", axum::routing::post(pause_campaign_handler))
        .route("/campaigns/:id/resume", axum::routing::post(resume_campaign_handler))
        .route("/campaigns/:id/duplicate", axum::routing::post(duplicate_campaign_handler))
        .route("/campaigns/:id/ab-test", axum::routing::post(create_ab_test_handler))
        // Contacts
        .route("/contacts", get(list_contacts_handler))
        .route("/contacts", axum::routing::post(create_contact_handler))
        .route("/contacts/:id", get(get_contact_handler))
        .route("/contacts/:id", axum::routing::put(update_contact_handler))
        .route("/contacts/:id", axum::routing::delete(delete_contact_handler))
        // Contact lists
        .route("/contact-lists", get(list_contact_lists_handler))
        .route("/contact-lists", axum::routing::post(create_contact_list_handler))
        .route("/contact-lists/:id", get(get_contact_list_handler))
        .route("/contact-lists/:id", axum::routing::put(update_contact_list_handler))
        .route("/contact-lists/:id", axum::routing::delete(delete_contact_list_handler))
        // Contact import/export
        .route("/contacts/import", axum::routing::post(import_contacts_handler))
        .route("/contacts/export", get(export_contacts_handler))
        .route("/contacts/stats", get(contact_stats_handler))
        .route("/contacts/segment", axum::routing::post(segment_contacts_handler))
        .route("/contacts/bulk-update", axum::routing::put(bulk_update_contacts_handler))
        // Templates
        .route("/templates", get(list_templates_handler))
        .route("/templates", axum::routing::post(create_template_handler))
        .route("/templates/:id", get(get_template_handler))
        .route("/templates/:id", axum::routing::put(update_template_handler))
        .route("/templates/:id", axum::routing::delete(delete_template_handler))
        // Organizations
        .route("/organizations", axum::routing::post(create_organization_handler))
        .route("/organizations/:id", get(get_organization_handler))
        .route("/organizations/:id", axum::routing::put(update_organization_handler))
        .route("/organizations/:id/users", get(get_organization_users_handler))
        .route("/organizations/:id/users", axum::routing::post(create_organization_user_handler))
        // Analytics
        .route("/analytics/overview", get(overview_handler))
        .route("/analytics/campaigns/:id", get(campaign_analytics_handler))
        // Email tracking
        .route("/track/open/:campaign_id/:contact_id", get(track_open_handler))
        .route("/track/click/:campaign_id/:contact_id", get(track_click_handler))
        .route("/unsubscribe/:contact_id/:token", get(unsubscribe_handler))
        // Admin
        .route("/admin/organizations", get(list_organizations_handler))
        .route("/admin/organizations/:id/impersonate", axum::routing::post(impersonate_organization_handler))
        .route("/admin/system/stats", get(system_stats_handler))
        .route("/admin/system/config", get(get_system_config_handler))
        .route("/admin/system/config", axum::routing::put(update_system_config_handler))
        .layer(middleware::from_fn_with_state(app_state.clone(), auth_middleware));

    // Combine all routes
    let app = Router::new()
        .nest("/api", public_routes)
        .nest("/api", protected_routes)
        .layer(cors)
        .with_state(app_state);

    app
}

#[derive(Clone)]
pub struct AppState {
    pub database: Database,
    pub redis_connection: redis::aio::MultiplexedConnection,
    pub config: AppConfig,
    pub smtp_service: Arc<SmtpService>,
    pub queue_service: Arc<QueueService>,
    pub contact_service: Arc<ContactService>,
    pub campaign_service: Arc<CampaignService>,
}
