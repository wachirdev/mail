use axum::{
    extract::{State, Path, Query},
    response::{Html, Redirect, Response},
    Json,
    http::StatusCode,
    body::Body,
};
use axum_extra::extract::Multipart;
use serde_json::json;
use std::collections::HashMap;
use redis::aio::ConnectionLike;

use crate::{
    models::ApiResponse,
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

// Re-export handlers
pub mod auth;
pub mod campaign;
pub mod contact;
pub mod contact_list;
pub mod template;
pub mod organization;
pub mod admin;
pub mod analytics;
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
    let redis_health = match redis::cmd("PING").query_async::<_, String>(&mut state.redis_connection.clone()).await {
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

// Email tracking handlers
pub async fn track_open_handler(
    Path((campaign_id, contact_id)): axum::extract::Path<(String, String)>,
    State(state): State<AppState>,
) -> Result<axum::response::Response<Body>, StatusCode> {
    let campaign_uuid = uuid::Uuid::parse_str(&campaign_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let contact_uuid = uuid::Uuid::parse_str(&contact_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Track open event
    if let Err(_) = state.smtp_service.track_email_event(
        campaign_uuid,
        contact_uuid,
        "opened",
        None,
        &state.database,
        "org_demo", // TODO: Get schema from organization context
    ).await {
        // Log error but don't fail the request
        tracing::warn!("Failed to track open event for campaign {} contact {}", campaign_id, contact_id);
    }

    // Return 1x1 transparent pixel
    let pixel = "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    let pixel_data = base64::decode(pixel).unwrap_or_default();

    let response = axum::response::Response::builder()
        .header("Content-Type", "image/gif")
        .header("Cache-Control", "no-cache, no-store, must-revalidate")
        .body(Body::from(pixel_data))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(response)
}

pub async fn track_click_handler(
    Path((campaign_id, contact_id)): axum::extract::Path<(String, String)>,
    Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    State(state): State<AppState>,
) -> Result<axum::response::Response<Body>, StatusCode> {
    let campaign_uuid = uuid::Uuid::parse_str(&campaign_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let contact_uuid = uuid::Uuid::parse_str(&contact_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Track click event with link URL metadata
    let metadata = params.get("url").map(|url| {
        serde_json::json!({ "link_url": url })
    });

    if let Err(_) = state.smtp_service.track_email_event(
        campaign_uuid,
        contact_uuid,
        "clicked",
        metadata,
        &state.database,
        "org_demo", // TODO: Get schema from organization context
    ).await {
        // Log error but don't fail the request
        tracing::warn!("Failed to track click event for campaign {} contact {}", campaign_id, contact_id);
    }

    // Redirect to the original URL or return success
    if let Some(url) = params.get("url") {
        let response = axum::response::Response::builder()
            .status(302)
            .header("Location", url)
            .body(Body::empty())
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(response)
    } else {
        let response = axum::response::Response::builder()
            .status(200)
            .body(Body::from("Click tracked"))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(response)
    }
}

pub async fn unsubscribe_handler(
    Path((contact_id, token)): axum::extract::Path<(String, String)>,
    State(state): State<AppState>,
) -> Result<axum::response::Html<String>, StatusCode> {
    let contact_uuid = uuid::Uuid::parse_str(&contact_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let campaign_uuid = uuid::Uuid::nil(); // Use nil UUID for general unsubscribe

    // Validate token
    if !state.smtp_service.validate_unsubscribe_token(&token, contact_uuid, campaign_uuid) {
        return Ok(axum::response::Html::from(r#"
            <!DOCTYPE html>
            <html>
            <head><title>Unsubscribe - Invalid Token</title></head>
            <body>
                <h1>Invalid Unsubscribe Link</h1>
                <p>The unsubscribe link is invalid or has expired.</p>
            </body>
            </html>
        "#.to_string()));
    }

    // Process unsubscribe
    if let Err(_) = state.smtp_service.unsubscribe_contact(
        contact_uuid,
        campaign_uuid,
        &state.database,
        "org_demo", // TODO: Get schema from organization context
    ).await {
        return Ok(axum::response::Html::from(r#"
            <!DOCTYPE html>
            <html>
            <head><title>Unsubscribe - Error</title></head>
            <body>
                <h1>Unsubscribe Error</h1>
                <p>There was an error processing your unsubscribe request. Please try again later.</p>
            </body>
            </html>
        "#.to_string()));
    }

    Ok(axum::response::Html::from(r#"
        <!DOCTYPE html>
        <html>
        <head><title>Unsubscribe - Success</title></head>
        <body>
            <h1>Successfully Unsubscribed</h1>
            <p>You have been successfully unsubscribed from our mailing list.</p>
            <p>You will no longer receive emails from us.</p>
        </body>
        </html>
    "#.to_string()))
}

// Contact management handlers
pub async fn import_contacts_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    mut multipart: Multipart,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let mut csv_data = Vec::new();
    let mut list_id = None;
    let mut skip_duplicates = true;
    let mut update_existing = false;

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("").to_string();

        match name.as_str() {
            "csv_file" => {
                csv_data = field.bytes().await.unwrap_or_default().to_vec();
            }
            "list_id" => {
                match field.text().await {
                    Ok(text) => {
                        if let Ok(uuid) = uuid::Uuid::parse_str(&text) {
                            list_id = Some(uuid);
                        }
                    }
                    Err(_) => {}
                }
            }
            "skip_duplicates" => {
                match field.text().await {
                    Ok(text) => skip_duplicates = text == "true",
                    Err(_) => {}
                }
            }
            "update_existing" => {
                match field.text().await {
                    Ok(text) => update_existing = text == "true",
                    Err(_) => {}
                }
            }
            _ => {}
        }
    }

    if csv_data.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let options = crate::services::contact::ContactImportOptions {
        skip_duplicates,
        update_existing,
        list_id,
        tags: None,
        custom_fields: None,
    };

    match state.contact_service.import_contacts_csv(
        &csv_data,
        options,
        &authenticated_user.organization.id.to_string(),
        authenticated_user.user.id
    ).await {
        Ok(result) => {
            let response = serde_json::json!({
                "total_processed": result.total_processed,
                "successfully_imported": result.successfully_imported,
                "duplicates_skipped": result.duplicates_skipped,
                "errors": result.errors,
                "invalid_emails": result.invalid_emails
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            let error_response = serde_json::json!({
                "error": e.to_string()
            });
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

pub async fn export_contacts_handler(
    State(state): State<AppState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
    authenticated_user: AuthenticatedUser,
) -> Result<axum::response::Response<Body>, StatusCode> {
    let list_id = params.get("list_id")
        .and_then(|s| uuid::Uuid::parse_str(s).ok());
    let status = params.get("status").cloned();

    match state.contact_service.export_contacts_csv(
        &authenticated_user.organization.id.to_string(),
        list_id,
        status
    ).await {
        Ok(csv_data) => {
            let response = axum::response::Response::builder()
                .header("Content-Type", "text/csv")
                .header("Content-Disposition", "attachment; filename=\"contacts.csv\"")
                .body(Body::from(csv_data))
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(response)
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

pub async fn contact_stats_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    match state.contact_service.get_contact_stats(&authenticated_user.organization.id.to_string()).await {
        Ok(stats) => {
            let response = serde_json::json!({
                "total_contacts": stats.total_contacts,
                "active_contacts": stats.active_contacts,
                "unsubscribed_contacts": stats.unsubscribed_contacts,
                "bounced_contacts": stats.bounced_contacts,
                "total_lists": stats.total_lists
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

#[derive(serde::Deserialize)]
pub struct SegmentationRequest {
    pub status: Option<String>,
    pub list_id: Option<String>,
    pub tag: Option<String>,
    pub custom_field_key: Option<String>,
    pub custom_field_value: Option<String>,
    pub subscribed_after: Option<String>,
    pub subscribed_before: Option<String>,
}

pub async fn segment_contacts_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    Json(request): Json<SegmentationRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let criteria = crate::services::contact::ContactSegmentationCriteria {
        status: request.status,
        list_id: request.list_id.and_then(|s| uuid::Uuid::parse_str(&s).ok()),
        tag: request.tag,
        custom_field: match (request.custom_field_key, request.custom_field_value) {
            (Some(key), Some(value)) => Some((key, value)),
            _ => None
        },
        subscribed_after: request.subscribed_after
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc)),
        subscribed_before: request.subscribed_before
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc)),
    };

    match state.contact_service.segment_contacts(
        &authenticated_user.organization.id.to_string(),
        criteria
    ).await {
        Ok(contacts) => {
            let response = serde_json::json!({
                "contacts": contacts,
                "count": contacts.len()
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

#[derive(serde::Deserialize)]
pub struct BulkUpdateRequest {
    pub contact_ids: Vec<String>,
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
    pub custom_fields: Option<serde_json::Value>,
}

pub async fn bulk_update_contacts_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    Json(request): Json<BulkUpdateRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let contact_ids: Vec<uuid::Uuid> = request.contact_ids.iter()
        .filter_map(|s| uuid::Uuid::parse_str(s).ok())
        .collect();

    if contact_ids.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let updates = crate::services::contact::ContactUpdate {
        status: request.status,
        tags: request.tags,
        custom_fields: request.custom_fields,
    };

    match state.contact_service.bulk_update_contacts(
        &contact_ids,
        updates,
        &authenticated_user.organization.id.to_string()
    ).await {
        Ok(updated_count) => {
            let response = serde_json::json!({
                "updated_count": updated_count
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

// Campaign management handlers
pub async fn pause_campaign_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let campaign_uuid = uuid::Uuid::parse_str(&campaign_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Check permissions
    if !authenticated_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    match state.campaign_service.pause_campaign(campaign_uuid, &authenticated_user.organization.id.to_string()).await {
        Ok(()) => {
            let response = serde_json::json!({
                "message": "Campaign paused successfully",
                "campaign_id": campaign_id,
                "status": "paused"
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            let error_response = serde_json::json!({
                "error": e.to_string()
            });
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

pub async fn resume_campaign_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let campaign_uuid = uuid::Uuid::parse_str(&campaign_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Check permissions
    if !authenticated_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    match state.campaign_service.resume_campaign(campaign_uuid, &authenticated_user.organization.id.to_string()).await {
        Ok(()) => {
            let response = serde_json::json!({
                "message": "Campaign resumed successfully",
                "campaign_id": campaign_id,
                "status": "sending"
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            let error_response = serde_json::json!({
                "error": e.to_string()
            });
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[derive(serde::Deserialize)]
pub struct DuplicateCampaignRequest {
    pub name: String,
}

pub async fn duplicate_campaign_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    authenticated_user: AuthenticatedUser,
    Json(request): Json<DuplicateCampaignRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let campaign_uuid = uuid::Uuid::parse_str(&campaign_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Check permissions
    if !authenticated_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    match state.campaign_service.duplicate_campaign(
        campaign_uuid,
        &authenticated_user.organization.id.to_string(),
        Some(request.name),
        authenticated_user.user.id
    ).await {
        Ok(new_campaign_id) => {
            let response = serde_json::json!({
                "message": "Campaign duplicated successfully",
                "original_campaign_id": campaign_id,
                "new_campaign_id": new_campaign_id.to_string()
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            let error_response = serde_json::json!({
                "error": e.to_string()
            });
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[derive(serde::Deserialize)]
pub struct ABTestRequest {
    pub test_name: String,
    pub variable: String, // "subject" or "content"
    pub variants: Vec<ABTestVariant>,
    pub test_percentage: f64,
}

#[derive(serde::Deserialize)]
pub struct ABTestVariant {
    pub name: String,
    pub subject: Option<String>,
    pub html_content: Option<String>,
    pub text_content: Option<String>,
}

pub async fn create_ab_test_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    authenticated_user: AuthenticatedUser,
    Json(request): Json<ABTestRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let campaign_uuid = uuid::Uuid::parse_str(&campaign_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Check permissions
    if !authenticated_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Basic validation
    if request.variants.len() < 2 {
        return Err(StatusCode::BAD_REQUEST);
    }

    if request.test_percentage <= 0.0 || request.test_percentage > 100.0 {
        return Err(StatusCode::BAD_REQUEST);
    }

    // For now, just return a success response with the test configuration
    // In a full implementation, this would create A/B test records in the database
    let response = serde_json::json!({
        "message": "A/B test created successfully",
        "campaign_id": campaign_id,
        "test_name": request.test_name,
        "variable": request.variable,
        "variants_count": request.variants.len(),
        "test_percentage": request.test_percentage,
        "status": "created"
    });

    Ok(Json(ApiResponse::success(response)))
}
