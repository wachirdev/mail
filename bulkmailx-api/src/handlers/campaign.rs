use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};
use uuid::Uuid;
use sqlx::Arguments;

use crate::{
    models::{ApiResponse, Campaign, CampaignStatus, CreateCampaignRequest, UpdateCampaignRequest, Contact},
    database::Database,
    routes::AppState,
    services::smtp::SmtpService,
    services::queue::{QueueService, CampaignJob},
    utils::errors::AppError,
    middleware::auth::AuthenticatedUser,
};

#[derive(Debug, Deserialize)]
pub struct CampaignQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub status: Option<String>,
}

pub async fn list_campaigns_handler(
    auth_user: AuthenticatedUser,
    State(state): State<AppState>,
    Query(query): Query<CampaignQuery>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let page = query.page.unwrap_or(1);
    let per_page = query.per_page.unwrap_or(20);
    let offset = (page - 1) * per_page;

    let schema_name = state.database
        .get_schema_for_organization(&auth_user.claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Build query with optional status filter
    let (query_str, mut args) = if let Some(status_filter) = &query.status {
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(status_filter);
        args.add(per_page as i64);
        args.add(offset as i64);
        (
            "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,
                    total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,
                    created_by, created_at, updated_at
             FROM campaigns WHERE status = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3",
            args
        )
    } else {
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(per_page as i64);
        args.add(offset as i64);
        (
            "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,
                    total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,
                    created_by, created_at, updated_at
             FROM campaigns ORDER BY created_at DESC LIMIT $1 OFFSET $2",
            args
        )
    };

    let campaigns: Vec<Campaign> = state.database
        .fetch_all_in_schema_with_args(&schema_name, query_str, args)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get total count
    let total_query = if let Some(status_filter) = &query.status {
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(status_filter);
        ("SELECT COUNT(*) FROM campaigns WHERE status = $1", args)
    } else {
        ("SELECT COUNT(*) FROM campaigns", sqlx::postgres::PgArguments::default())
    };

    let total: (i64,) = state.database
        .fetch_one_in_schema_with_args(&schema_name, total_query.0, total_query.1)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let total_pages = ((total.0 as f64) / (per_page as f64)).ceil() as u32;

    let response = serde_json::json!({
        "campaigns": campaigns,
        "pagination": {
            "page": page,
            "per_page": per_page,
            "total": total.0,
            "total_pages": total_pages
        }
    });

    Ok(Json(ApiResponse::success(response)))
}

pub async fn create_campaign_handler(
    auth_user: AuthenticatedUser,
    State(state): State<AppState>,
    Json(campaign_req): Json<CreateCampaignRequest>,
) -> Result<Json<ApiResponse<Campaign>>, StatusCode> {
    // Check permissions
    if !auth_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Validate contact lists if provided
    if let Some(contact_list_ids) = &campaign_req.contact_list_ids {
        if !contact_list_ids.is_empty() {
            let schema_name = state.database
                .get_schema_for_organization(&auth_user.claims.org)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

            // Check if contact lists exist and user has access
            for list_id in contact_list_ids {
                let list_id_uuid = Uuid::parse_str(list_id)
                    .map_err(|_| StatusCode::BAD_REQUEST)?;

                let mut args = sqlx::postgres::PgArguments::default();
                args.add(list_id_uuid);

                let exists: Option<(Uuid,)> = state.database
                    .fetch_optional_in_schema_with_args(
                        &schema_name,
                        "SELECT id FROM contact_lists WHERE id = $1",
                        args
                    )
                    .await
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

                if exists.is_none() {
                    return Err(StatusCode::BAD_REQUEST);
                }
            }
        }
    }

    // Calculate total recipients from contact lists
    let total_recipients = if let Some(contact_list_ids) = &campaign_req.contact_list_ids {
        if contact_list_ids.is_empty() {
            0
        } else {
            let schema_name = state.database
                .get_schema_for_organization(&auth_user.claims.org)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

            let placeholders: Vec<String> = (1..=contact_list_ids.len())
                .map(|i| format!("${}", i))
                .collect();
            let query = format!(
                "SELECT COUNT(*) FROM contacts WHERE list_id IN ({})",
                placeholders.join(",")
            );

            let mut args = sqlx::postgres::PgArguments::default();
            for list_id in contact_list_ids {
                let list_id_uuid = Uuid::parse_str(list_id)
                    .map_err(|_| StatusCode::BAD_REQUEST)?;
                args.add(list_id_uuid);
            }

            let count: (i64,) = state.database
                .fetch_one_in_schema_with_args(&schema_name, &query, args)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

            count.0 as i32
        }
    } else {
        0
    };

    // Create campaign in database
    let schema_name = state.database
        .get_schema_for_organization(&auth_user.claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let campaign_id = Uuid::new_v4();
    let status = if campaign_req.is_draft {
            CampaignStatus::Draft
        } else {
            CampaignStatus::Scheduled
    };

    let scheduled_at = campaign_req
            .scheduled_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id);
    args.add(&campaign_req.name);
    args.add(&campaign_req.subject);
    args.add(&campaign_req.from_name);
    args.add(&campaign_req.from_email);
    args.add(&campaign_req.html_content);
    args.add(&campaign_req.text_content);
    args.add(&status);
    args.add(&scheduled_at);
    args.add(total_recipients);
    args.add(auth_user.user.id);

    state.database
        .execute_in_schema_with_args(
            &schema_name,
            "INSERT INTO campaigns (id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 0, 0, 0, 0, 0, 0, $11)",
            args
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Create campaign-contact list relationships
    if let Some(contact_list_ids) = &campaign_req.contact_list_ids {
        for list_id in contact_list_ids {
            let list_id_uuid = Uuid::parse_str(list_id)
                .map_err(|_| StatusCode::BAD_REQUEST)?;

            let mut args = sqlx::postgres::PgArguments::default();
            args.add(campaign_id);
            args.add(list_id_uuid);

            state.database
                .execute_in_schema_with_args(
                    &schema_name,
                    "INSERT INTO campaign_contact_lists (campaign_id, contact_list_id) VALUES ($1, $2)",
                    args
                )
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }
    }

    let campaign = Campaign {
        id: campaign_id,
        name: campaign_req.name,
        subject: campaign_req.subject,
        from_name: campaign_req.from_name,
        from_email: campaign_req.from_email,
        html_content: campaign_req.html_content,
        text_content: campaign_req.text_content,
        status,
        scheduled_at,
        sent_at: None,
        total_recipients,
        sent_count: 0,
        delivered_count: 0,
        opened_count: 0,
        clicked_count: 0,
        bounced_count: 0,
        complained_count: 0,
        created_by: auth_user.user.id,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    };

    Ok(Json(ApiResponse::success(campaign)))
}

pub async fn get_campaign_handler(
    auth_user: AuthenticatedUser,
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
) -> Result<Json<ApiResponse<Campaign>>, StatusCode> {
    let campaign_id_uuid = Uuid::parse_str(&campaign_id)
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    let schema_name = state.database
        .get_schema_for_organization(&auth_user.claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id_uuid);

    let campaign: Campaign = state.database
        .fetch_one_in_schema_with_args(
            &schema_name,
            "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,
                    total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,
                    created_by, created_at, updated_at
             FROM campaigns WHERE id = $1",
            args
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    // Check if user has access to this campaign (either created it or is admin)
    if campaign.created_by != auth_user.user.id && !auth_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    Ok(Json(ApiResponse::success(campaign)))
}

pub async fn update_campaign_handler(
    auth_user: AuthenticatedUser,
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    Json(update_req): Json<UpdateCampaignRequest>,
) -> Result<Json<ApiResponse<Campaign>>, StatusCode> {
    let campaign_id_uuid = Uuid::parse_str(&campaign_id)
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    let schema_name = state.database
        .get_schema_for_organization(&auth_user.claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Check if campaign exists and user has access
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id_uuid);

    let existing_campaign: Option<Campaign> = state.database
        .fetch_optional_in_schema_with_args(
            &schema_name,
            "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,
                    total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,
                    created_by, created_at, updated_at
             FROM campaigns WHERE id = $1",
            args
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut campaign = match existing_campaign {
        Some(c) => c,
        None => return Err(StatusCode::NOT_FOUND),
    };

    // Check permissions
    if campaign.created_by != auth_user.user.id && !auth_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Don't allow updating sent campaigns
    if matches!(campaign.status, CampaignStatus::Sent | CampaignStatus::Sending) {
        return Err(StatusCode::BAD_REQUEST);
    }

    // Build update query dynamically
    let mut update_fields = Vec::new();
    let mut args = sqlx::postgres::PgArguments::default();
    let mut param_count = 1;

    if let Some(name) = &update_req.name {
        update_fields.push(format!("name = ${}", param_count));
        args.add(name);
        campaign.name = name.clone();
        param_count += 1;
    }

    if let Some(subject) = &update_req.subject {
        update_fields.push(format!("subject = ${}", param_count));
        args.add(subject);
        campaign.subject = subject.clone();
        param_count += 1;
    }

    if let Some(from_name) = &update_req.from_name {
        update_fields.push(format!("from_name = ${}", param_count));
        args.add(from_name);
        campaign.from_name = from_name.clone();
        param_count += 1;
    }

    if let Some(from_email) = &update_req.from_email {
        update_fields.push(format!("from_email = ${}", param_count));
        args.add(from_email);
        campaign.from_email = from_email.clone();
        param_count += 1;
    }

    if let Some(html_content) = &update_req.html_content {
        update_fields.push(format!("html_content = ${}", param_count));
        args.add(html_content);
        campaign.html_content = html_content.clone();
        param_count += 1;
    }

    if let Some(text_content) = &update_req.text_content {
        update_fields.push(format!("text_content = ${}", param_count));
        args.add(text_content);
        campaign.text_content = Some(text_content.clone());
        param_count += 1;
    } else if update_req.text_content.is_some() && update_req.text_content.as_ref().unwrap().is_empty() {
        update_fields.push("text_content = NULL".to_string());
        campaign.text_content = None;
    }

    if let Some(scheduled_at_str) = &update_req.scheduled_at {
        if let Some(scheduled_at) = DateTime::parse_from_rfc3339(scheduled_at_str).ok() {
            update_fields.push(format!("scheduled_at = ${}", param_count));
            args.add(scheduled_at.with_timezone(&Utc));
            campaign.scheduled_at = Some(scheduled_at.with_timezone(&Utc));
            param_count += 1;
        }
    }

    // Add updated_at and campaign_id
    update_fields.push("updated_at = NOW()".to_string());
    campaign.updated_at = Utc::now();
    args.add(campaign_id_uuid);

    if !update_fields.is_empty() {
        let query = format!(
            "UPDATE campaigns SET {} WHERE id = ${}",
            update_fields.join(", "),
            param_count
        );

        state.database
            .execute_in_schema_with_args(&schema_name, &query, args)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }

    Ok(Json(ApiResponse::success(campaign)))
}

pub async fn delete_campaign_handler(
    auth_user: AuthenticatedUser,
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let campaign_id_uuid = Uuid::parse_str(&campaign_id)
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    let schema_name = state.database
        .get_schema_for_organization(&auth_user.claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Check if campaign exists and user has access
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id_uuid);

    let campaign: Option<(Uuid, String, Uuid)> = state.database
        .fetch_optional_in_schema_with_args(
            &schema_name,
            "SELECT id, status, created_by FROM campaigns WHERE id = $1",
            args
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let (campaign_id_db, status_str, created_by) = match campaign {
        Some(c) => c,
        None => return Err(StatusCode::NOT_FOUND),
    };

    // Check permissions
    if created_by != auth_user.user.id && !auth_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Only allow deletion of draft campaigns
    if status_str != "draft" {
        return Err(StatusCode::BAD_REQUEST);
    }

    // Delete campaign (cascade will handle related records)
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id_uuid);

    state.database
        .execute_in_schema_with_args(
            &schema_name,
            "DELETE FROM campaigns WHERE id = $1",
            args
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let response = serde_json::json!({
        "message": "Campaign deleted successfully",
        "campaign_id": campaign_id
    });

    Ok(Json(ApiResponse::success(response)))
}

pub async fn send_campaign_handler(
    auth_user: AuthenticatedUser,
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    // Check permissions
    if !auth_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    let campaign_id_uuid = Uuid::parse_str(&campaign_id)
        .map_err(|_| StatusCode::BAD_REQUEST)?;

    // Get campaign details
    let campaign_result = get_campaign_details(&state.database, campaign_id_uuid, &auth_user.claims.org).await;
    let campaign = match campaign_result {
        Ok(Some(campaign)) => campaign,
        Ok(None) => return Err(StatusCode::NOT_FOUND),
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };

    // Validate campaign can be sent
    if campaign.status != CampaignStatus::Draft && campaign.status != CampaignStatus::Scheduled {
        let response = serde_json::json!({
            "error": "Campaign cannot be sent in current status",
            "current_status": campaign.status,
            "campaign_id": campaign_id
        });
        return Err(StatusCode::BAD_REQUEST);
    }

    // Update campaign status to sending
    if let Err(_) = update_campaign_status(&state.database, campaign_id_uuid, &auth_user.claims.org, CampaignStatus::Sending).await {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }

    // Get campaign contacts
    let contacts = match get_campaign_contacts(&state.database, campaign_id_uuid, &auth_user.claims.org).await {
        Ok(contacts) => contacts,
        Err(_) => {
            let _ = update_campaign_status(&state.database, campaign_id_uuid, &auth_user.claims.org, CampaignStatus::Draft).await;
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    if contacts.is_empty() {
        let response = serde_json::json!({
            "error": "No contacts found for campaign",
            "campaign_id": campaign_id
        });
        return Err(StatusCode::BAD_REQUEST);
    }

    // Create campaign job for queue
    let contact_ids: Vec<Uuid> = contacts.iter().map(|c| c.id).collect();
    let campaign_job = CampaignJob {
        campaign_id: campaign.id,
        organization_id: contacts.first().map(|c| c.organization_id).unwrap_or(Uuid::new_v4()),
        contact_ids,
    };

    // Queue campaign for processing
    match state.queue_service.enqueue_campaign(campaign_job).await {
        Ok(_) => {
            let response = serde_json::json!({
                "message": "Campaign queued for sending",
                "campaign_id": campaign_id,
                "contacts_count": contacts.len(),
                "status": "queued"
            });

            Ok(Json(ApiResponse::success(response)))
        }
        Err(error) => {
            // Update campaign status back to draft on error
            let _ = update_campaign_status(&state.database, campaign_id_uuid, &auth_user.claims.org, CampaignStatus::Draft).await;

            let response = serde_json::json!({
                "error": "Failed to queue campaign",
                "details": error.to_string(),
                "campaign_id": campaign_id
            });

            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

// Helper functions for campaign operations
async fn get_campaign_details(db: &Database, campaign_id: Uuid, organization_id: &str) -> Result<Option<Campaign>, Box<dyn std::error::Error>> {
    let schema_name = db.get_schema_for_organization(organization_id).await?;

    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id);

    let campaign = db.fetch_one_in_schema_with_args::<Campaign>(
        &schema_name,
        "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,
                total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,
                created_by, created_at, updated_at
         FROM campaigns WHERE id = $1",
        args
    ).await?;

    Ok(Some(campaign))
}

async fn update_campaign_status(db: &Database, campaign_id: Uuid, organization_id: &str, status: CampaignStatus) -> Result<(), Box<dyn std::error::Error>> {
    let schema_name = db.get_schema_for_organization(organization_id).await?;

    let mut args = sqlx::postgres::PgArguments::default();
    args.add(&status);
    args.add(campaign_id);

    db.execute_in_schema_with_args(
        &schema_name,
        "UPDATE campaigns SET status = $1, updated_at = NOW() WHERE id = $2",
        args
    ).await?;

    tracing::info!("Campaign {} status updated to {:?}", campaign_id, status);
    Ok(())
}

async fn update_campaign_stats(db: &Database, campaign_id: Uuid, contact_id: Uuid, message_id: &str, status: &str, organization_id: &str) -> Result<(), Box<dyn std::error::Error>> {
    let schema_name = db.get_schema_for_organization(organization_id).await?;

    // Insert campaign send record
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id);
    args.add(contact_id);
    args.add(message_id);
    args.add(status);

    db.execute_in_schema_with_args(
        &schema_name,
        "INSERT INTO campaign_sends (campaign_id, contact_id, message_id, status) VALUES ($1, $2, $3, $4)",
        args
    ).await?;

    // Update campaign sent count
    let mut campaign_args = sqlx::postgres::PgArguments::default();
    campaign_args.add(campaign_id);

    db.execute_in_schema_with_args(
        &schema_name,
        "UPDATE campaigns SET sent_count = sent_count + 1 WHERE id = $1",
        campaign_args
    ).await?;

    tracing::info!("Campaign {} sent email to contact {} (status: {})", campaign_id, contact_id, status);
    Ok(())
}

async fn send_campaign_emails(state: &AppState, campaign: &Campaign, organization_id: &str) -> Result<u32, Box<dyn std::error::Error>> {
    let mut sent_count = 0;

    // Get contacts for this campaign
    let contacts = get_campaign_contacts(&state.database, campaign.id, organization_id).await?;

    for contact in contacts {
        match send_single_email(&state.smtp_service, campaign, &contact).await {
            Ok(message_id) => {
                sent_count += 1;
                // Track email delivery status in database
                if let Err(e) = update_campaign_stats(&state.database, campaign.id, contact.id, &message_id, "sent", &auth_user.claims.org).await {
                    tracing::warn!("Failed to track email status for {}: {}", contact.email, e);
                }
                tracing::info!("Email sent to: {} (ID: {})", contact.email, message_id);
            }
            Err(e) => {
                tracing::warn!("Failed to send email to {}: {}", contact.email, e);
                // Record bounce in database
                if let Err(track_err) = update_campaign_stats(&state.database, campaign.id, contact.id, "", "bounced", &auth_user.claims.org).await {
                    tracing::warn!("Failed to track bounce for {}: {}", contact.email, track_err);
                }
            }
        }
    }

    Ok(sent_count)
}

async fn get_campaign_contacts(db: &Database, campaign_id: Uuid, organization_id: &str) -> Result<Vec<Contact>, Box<dyn std::error::Error>> {
    let schema_name = db.get_schema_for_organization(organization_id).await?;

    // Get contact list IDs for this campaign
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(campaign_id);

    let contact_list_ids: Vec<(Uuid,)> = db.fetch_all_in_schema_with_args(
        &schema_name,
        "SELECT cl.id FROM contact_lists cl
         INNER JOIN campaign_contact_lists ccl ON cl.id = ccl.contact_list_id
         WHERE ccl.campaign_id = $1",
        args
    ).await?;

    if contact_list_ids.is_empty() {
        return Ok(vec![]);
    }

    let list_ids: Vec<Uuid> = contact_list_ids.into_iter().map(|(id,)| id).collect();

    // Get contacts from these lists
    let mut contacts = Vec::new();
    for list_id in list_ids {
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(list_id);

        let list_contacts: Vec<Contact> = db.fetch_all_in_schema_with_args(
            &schema_name,
            "SELECT id, email, first_name, last_name, company, job_title, tags, custom_fields, status,
                    organization_id, subscribed_at, unsubscribed_at, list_id, created_at, updated_at
             FROM contacts WHERE list_id = $1 AND status = 'active'",
            args
        ).await?;

        contacts.extend(list_contacts);
    }

    Ok(contacts)
}

async fn send_single_email(
    smtp_service: &std::sync::Arc<SmtpService>,
    campaign: &Campaign,
    contact: &Contact,
) -> Result<String, Box<dyn std::error::Error>> {
    // Personalize the email content
    let personalized_html = personalize_content(&campaign.html_content, contact);
    let personalized_subject = personalize_content(&campaign.subject, contact);

    // Send the email
    let message_id = smtp_service.send_email(
        &contact.email,
        Some(&format!("{} {}", contact.first_name.as_deref().unwrap_or(""), contact.last_name.as_deref().unwrap_or("")).trim()),
        &personalized_subject,
        &personalized_html,
        campaign.text_content.as_deref(),
        Some({
            let mut headers = HashMap::new();
            headers.insert("X-Campaign-ID".to_string(), campaign.id.to_string());
            headers.insert("X-Contact-ID".to_string(), contact.id.to_string());
            headers.insert("List-Unsubscribe".to_string(),
                format!("<mailto:unsubscribe@{}?subject=unsubscribe-{}>",
                    "bulkmailx.local", contact.id));
            headers
        })
    ).await?;

    Ok(message_id)
}

fn personalize_content(content: &str, contact: &Contact) -> String {
    let mut personalized = content.to_string();

    // Replace merge tags
    personalized = personalized.replace("{{first_name}}", contact.first_name.as_deref().unwrap_or(""));
    personalized = personalized.replace("{{last_name}}", contact.last_name.as_deref().unwrap_or(""));
    personalized = personalized.replace("{{email}}", &contact.email);
    personalized = personalized.replace("{{company}}", contact.company.as_deref().unwrap_or(""));
    personalized = personalized.replace("{{job_title}}", contact.job_title.as_deref().unwrap_or(""));

    personalized
}
