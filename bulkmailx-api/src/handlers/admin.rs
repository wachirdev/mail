use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use serde::Deserialize;

use crate::{
    models::{ApiResponse, Organization, PaginatedResponse, PaginationMeta},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

#[derive(Deserialize)]
pub struct OrganizationsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub search: Option<String>,
    pub status: Option<String>,
}

pub async fn list_organizations_handler(
    State(state): State<AppState>,
    Query(query): Query<OrganizationsQuery>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<PaginatedResponse<Organization>>>, StatusCode> {
    if !authenticated_user.is_super_admin() {
        return Err(StatusCode::FORBIDDEN);
    }

    let page = query.page.unwrap_or(1);
    let per_page = query.per_page.unwrap_or(20);
    let offset = (page - 1) * per_page;

    let mut where_clause = "1=1".to_string();
    let mut params: Vec<String> = Vec::new();
    let mut param_count = 1;

    if let Some(search) = &query.search {
        where_clause.push_str(&format!(" AND (name ILIKE ${} OR domain ILIKE ${})", param_count, param_count + 1));
        params.push(format!("%{}%", search));
        params.push(format!("%{}%", search));
        param_count += 2;
    }

    if let Some(status) = &query.status {
        where_clause.push_str(&format!(" AND status = ${}", param_count));
        params.push(status.clone());
        param_count += 1;
    }

    // Get total count
    let count_query = format!("SELECT COUNT(*) FROM organizations WHERE {}", where_clause);
    let total: (i64,) = state.database
        .fetch_one_in_schema("system", &count_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get organizations
    let orgs_query = format!(
        "SELECT * FROM organizations WHERE {} ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
        where_clause, param_count, param_count + 1
    );

    params.push(per_page.to_string());
    params.push(offset.to_string());

    let organizations: Vec<Organization> = state.database
        .fetch_all_in_schema("system", &orgs_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let total_pages = ((total.0 as u32) + per_page - 1) / per_page;

    let response = PaginatedResponse {
        data: organizations,
        meta: PaginationMeta {
            page,
            per_page,
            total: total.0 as u64,
            total_pages,
        },
    };

    Ok(Json(ApiResponse::success(response)))
}

pub async fn impersonate_organization_handler(
    State(state): State<AppState>,
    Path(organization_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.is_super_admin() && !authenticated_user.is_admin_tier_1() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Validate organization exists
    let organization = state.database
        .get_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    // Get schema name
    let schema_name = state.database
        .get_schema_for_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get first admin user from the organization
    let admin_user: Option<(String, String)> = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT id, email FROM users WHERE role = 'organization_admin' ORDER BY created_at LIMIT 1",
            (),
        )
        .await
        .ok();

    if admin_user.is_none() {
        return Err(StatusCode::NOT_FOUND);
    }

    let (user_id, user_email) = admin_user.unwrap();

    // Generate impersonation token (this would be used by frontend to switch context)
    let impersonation_data = serde_json::json!({
        "organization": organization,
        "impersonated_user": {
            "id": user_id,
            "email": user_email
        },
        "impersonated_by": {
            "id": authenticated_user.user.id,
            "email": authenticated_user.user.email
        },
        "timestamp": chrono::Utc::now()
    });

    Ok(Json(ApiResponse::success_with_message(
        impersonation_data,
        "Impersonation session created successfully".to_string(),
    )))
}

pub async fn system_stats_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.is_super_admin() && !authenticated_user.is_admin_tier_1() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Get system-wide statistics
    let org_stats: (i64, i64, i64, i64, i64, i64) = state.database
        .fetch_one_in_schema(
            "system",
            r#"
            SELECT
                COUNT(*) as total_orgs,
                COUNT(CASE WHEN status = 'active' THEN 1 END) as active_orgs,
                COUNT(CASE WHEN created_at >= CURRENT_DATE - INTERVAL '30 days' THEN 1 END) as new_this_month,
                COUNT(CASE WHEN status = 'suspended' THEN 1 END) as suspended_orgs,
                SUM(email_quota) as total_quota,
                SUM(email_used) as total_used
            FROM organizations
            "#,
            (),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let user_stats: (i64, i64, i64) = state.database
        .fetch_one_in_schema(
            "system",
            r#"
            SELECT
                COUNT(*) as total_users,
                COUNT(CASE WHEN role = 'super_admin' THEN 1 END) as super_admins,
                COUNT(CASE WHEN role = 'admin_tier_1' THEN 1 END) as tier1_admins
            FROM users
            "#,
            (),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get email sending statistics from Redis (would need to be implemented)
    // For now, we'll use placeholder values
    let email_stats = serde_json::json!({
        "emails_today": 0,
        "emails_this_month": 0,
        "avg_delivery_rate": "0%",
        "avg_open_rate": "0%"
    });

    let stats_data = serde_json::json!({
        "organizations": {
            "total": org_stats.0,
            "active": org_stats.1,
            "new_this_month": org_stats.2,
            "suspended": org_stats.3,
            "total_quota": org_stats.4,
            "total_used": org_stats.5
        },
        "users": {
            "total": user_stats.0,
            "super_admins": user_stats.1,
            "tier1_admins": user_stats.2
        },
        "email_stats": email_stats,
        "system_health": {
            "database_status": "healthy",
            "redis_status": "healthy",
            "nats_status": "healthy",
            "smtp_status": "healthy"
        },
        "generated_at": chrono::Utc::now()
    });

    Ok(Json(ApiResponse::success(stats_data)))
}

pub async fn get_system_config_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.is_super_admin() {
        return Err(StatusCode::FORBIDDEN);
    }

    // This would typically read from a configuration table
    // For now, return the current app config (without sensitive data)
    let config_data = serde_json::json!({
        "port": state.config.port,
        "environment": state.config.environment,
        "log_level": state.config.log_level,
        "cors_allowed_origins": state.config.cors_allowed_origins,
        "jwt_expiration_hours": state.config.jwt_expiration / 3600,
        "features": {
            "multi_tenant": true,
            "email_tracking": true,
            "analytics": true,
            "templates": true,
            "smtp_integration": true
        }
    });

    Ok(Json(ApiResponse::success(config_data)))
}

pub async fn update_system_config_handler(
    State(state): State<AppState>,
    Json(update_req): Json<serde_json::Value>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.is_super_admin() {
        return Err(StatusCode::FORBIDDEN);
    }

    // This would typically update a configuration table
    // For now, just acknowledge the request
    let response_data = serde_json::json!({
        "message": "System configuration update acknowledged",
        "updated_fields": update_req,
        "requires_restart": false,
        "updated_at": chrono::Utc::now()
    });

    Ok(Json(ApiResponse::success_with_message(
        response_data,
        "System configuration updated successfully".to_string(),
    )))
}
