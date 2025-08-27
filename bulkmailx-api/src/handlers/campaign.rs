use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;

use crate::{
    models::{ApiResponse, Campaign, CreateCampaignRequest, PaginatedResponse, PaginationMeta, CampaignStatus},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

#[derive(Deserialize)]
pub struct CampaignQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub status: Option<CampaignStatus>,
}

pub async fn list_campaigns_handler(
    State(state): State<AppState>,
    Query(query): Query<CampaignQuery>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<PaginatedResponse<Campaign>>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let page = query.page.unwrap_or(1);
    let per_page = query.per_page.unwrap_or(20);
    let offset = (page - 1) * per_page;

    let mut where_clause = "1=1".to_string();
    let mut params: Vec<String> = Vec::new();
    let mut param_count = 1;

    if let Some(status) = &query.status {
        where_clause.push_str(&format!(" AND status = ${}", param_count));
        params.push(format!("{:?}", status).to_lowercase());
        param_count += 1;
    }

    // Get total count
    let count_query = format!("SELECT COUNT(*) FROM campaigns WHERE {}", where_clause);
    let total: (i64,) = state.database
        .fetch_one_in_schema(&schema_name, &count_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get campaigns
    let campaigns_query = format!(
        "SELECT * FROM campaigns WHERE {} ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
        where_clause, param_count, param_count + 1
    );

    params.push(per_page.to_string());
    params.push(offset.to_string());

    let campaigns: Vec<Campaign> = state.database
        .fetch_all_in_schema(&schema_name, &campaigns_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let total_pages = ((total.0 as u32) + per_page - 1) / per_page;

    let response = PaginatedResponse {
        data: campaigns,
        meta: PaginationMeta {
            page,
            per_page,
            total: total.0 as u64,
            total_pages,
        },
    };

    Ok(Json(ApiResponse::success(response)))
}

pub async fn create_campaign_handler(
    State(state): State<AppState>,
    Json(create_req): Json<CreateCampaignRequest>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<Campaign>>, StatusCode> {
    if let Err(_) = create_req.validate() {
        return Err(StatusCode::BAD_REQUEST);
    }

    if !authenticated_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Generate HTML content from template or use provided content
    let html_content = if create_req.html_content.is_empty() {
        generate_default_template(&create_req.subject, &authenticated_user.organization.name)
    } else {
        create_req.html_content.clone()
    };

    let campaign_id: (Uuid,) = state.database
        .fetch_one_in_schema(
            &schema_name,
            r#"
            INSERT INTO campaigns (
                name, subject, from_name, from_email, html_content, text_content,
                status, scheduled_at, created_by
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id
            "#,
            (
                &create_req.name,
                &create_req.subject,
                &create_req.from_name,
                &create_req.from_email,
                &html_content,
                create_req.text_content.as_deref(),
                &CampaignStatus::Draft,
                create_req.scheduled_at,
                &authenticated_user.user.id,
            ),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Add contacts to campaign if contact lists are provided
    if !create_req.contact_list_ids.is_empty() {
        for list_id in &create_req.contact_list_ids {
            let contacts: Vec<(Uuid, String)> = state.database
                .fetch_all_in_schema(
                    &schema_name,
                    "SELECT id, email FROM contacts WHERE list_id = $1",
                    (list_id,),
                )
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

            for (contact_id, email) in contacts {
                let _ = state.database
                    .execute_in_schema(
                        &schema_name,
                        r#"
                        INSERT INTO campaign_sends (
                            campaign_id, contact_id, contact_email, status
                        ) VALUES ($1, $2, $3, $4)
                        "#,
                        (
                            &campaign_id.0,
                            &contact_id,
                            &email,
                            &CampaignStatus::Draft,
                        ),
                    )
                    .await;
            }
        }
    }

    let campaign: Campaign = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM campaigns WHERE id = $1",
            (campaign_id.0,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        campaign,
        "Campaign created successfully".to_string(),
    )))
}

pub async fn get_campaign_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<Campaign>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let campaign: Campaign = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM campaigns WHERE id = $1 AND created_by = $2",
            (
                campaign_id.parse::<Uuid>().unwrap(),
                &authenticated_user.user.id,
            ),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success(campaign)))
}

pub async fn update_campaign_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    Json(update_req): Json<serde_json::Value>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<Campaign>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Build dynamic update query
    let mut query = "UPDATE campaigns SET updated_at = NOW()".to_string();
    let mut params: Vec<String> = Vec::new();
    let mut param_count = 1;

    if let Some(name) = update_req.get("name").and_then(|v| v.as_str()) {
        query.push_str(&format!(", name = ${}", param_count));
        params.push(name.to_string());
        param_count += 1;
    }

    if let Some(subject) = update_req.get("subject").and_then(|v| v.as_str()) {
        query.push_str(&format!(", subject = ${}", param_count));
        params.push(subject.to_string());
        param_count += 1;
    }

    if let Some(html_content) = update_req.get("html_content").and_then(|v| v.as_str()) {
        query.push_str(&format!(", html_content = ${}", param_count));
        params.push(html_content.to_string());
        param_count += 1;
    }

    if let Some(text_content) = update_req.get("text_content").and_then(|v| v.as_str()) {
        query.push_str(&format!(", text_content = ${}", param_count));
        params.push(text_content.to_string());
        param_count += 1;
    }

    if let Some(status) = update_req.get("status").and_then(|v| v.as_str()) {
        if let Ok(campaign_status) = serde_json::from_str::<CampaignStatus>(&format!("\"{}\"", status)) {
            query.push_str(&format!(", status = ${}", param_count));
            params.push(format!("{:?}", campaign_status).to_lowercase());
            param_count += 1;
        }
    }

    query.push_str(&format!(" WHERE id = ${} AND created_by = ${} RETURNING *", param_count, param_count + 1));
    params.push(campaign_id.clone());
    params.push(authenticated_user.user.id.to_string());

    let campaign: Campaign = state.database
        .fetch_one_in_schema(&schema_name, &query, &params)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success_with_message(
        campaign,
        "Campaign updated successfully".to_string(),
    )))
}

pub async fn delete_campaign_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let result = state.database
        .execute_in_schema(
            &schema_name,
            "DELETE FROM campaigns WHERE id = $1 AND created_by = $2",
            (
                campaign_id.parse::<Uuid>().unwrap(),
                &authenticated_user.user.id,
            ),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(Json(ApiResponse::success_with_message(
        serde_json::json!({ "deleted": true }),
        "Campaign deleted successfully".to_string(),
    )))
}

pub async fn send_campaign_handler(
    State(state): State<AppState>,
    Path(campaign_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Update campaign status to sending
    state.database
        .execute_in_schema(
            &schema_name,
            "UPDATE campaigns SET status = $1, sent_at = NOW() WHERE id = $2 AND created_by = $3",
            (
                &CampaignStatus::Sending,
                campaign_id.parse::<Uuid>().unwrap(),
                &authenticated_user.user.id,
            ),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Publish campaign to NATS for background processing
    let campaign_message = serde_json::json!({
        "campaign_id": campaign_id,
        "organization_id": authenticated_user.organization.id,
        "schema_name": schema_name,
        "user_id": authenticated_user.user.id
    });

    state.nats_client
        .publish("campaign.send", campaign_message.to_string().into())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        serde_json::json!({ "status": "queued" }),
        "Campaign queued for sending".to_string(),
    )))
}

fn generate_default_template(subject: &str, org_name: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{}</title>
</head>
<body style="font-family: Arial, sans-serif; margin: 0; padding: 20px; background-color: #f5f5f5;">
    <div style="max-width: 600px; margin: 0 auto; background-color: white; padding: 30px; border-radius: 10px;">
        <div style="text-align: center; margin-bottom: 30px;">
            <h1 style="color: #333; margin: 0;">{}</h1>
        </div>

        <div style="color: #666; line-height: 1.6;">
            <p>Hello {{{{first_name}}}} {{{{last_name}}}},</p>

            <p>Welcome to {}!</p>

            <div style="text-align: center; margin: 30px 0;">
                <a href="#" style="background-color: #007bff; color: white; padding: 12px 30px; text-decoration: none; border-radius: 5px; display: inline-block;">Learn More</a>
            </div>

            <p>If you have any questions, please don't hesitate to contact us.</p>

            <p>Best regards,<br>The {} Team</p>
        </div>

        <div style="margin-top: 40px; padding-top: 20px; border-top: 1px solid #eee; color: #999; font-size: 12px; text-align: center;">
            <p>You received this email because you subscribed to updates from {}.</p>
            <p><a href="#unsubscribe" style="color: #999;">Unsubscribe</a> | <a href="#" style="color: #999;">Update Preferences</a></p>
        </div>
    </div>
</body>
</html>"#,
        subject, subject, org_name, org_name, org_name
    )
}
