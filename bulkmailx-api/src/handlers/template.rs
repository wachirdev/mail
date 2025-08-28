use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use uuid::Uuid;
use sqlx::Arguments;

use crate::{
    models::{ApiResponse, Template, PaginatedResponse, PaginationMeta},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

#[derive(Deserialize)]
pub struct TemplateQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub category: Option<String>,
    pub search: Option<String>,
}

pub async fn list_templates_handler(
    State(state): State<AppState>,
    Query(query): Query<TemplateQuery>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<PaginatedResponse<Template>>>, StatusCode> {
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

    if let Some(category) = &query.category {
        where_clause.push_str(&format!(" AND category = ${}", param_count));
        params.push(category.clone());
        param_count += 1;
    }

    if let Some(search) = &query.search {
        where_clause.push_str(&format!(" AND (name ILIKE ${} OR html_content ILIKE ${})", param_count, param_count + 1));
        params.push(format!("%{}%", search));
        params.push(format!("%{}%", search));
        param_count += 2;
    }

    // Get total count
    let count_query = format!("SELECT COUNT(*) FROM templates WHERE {}", where_clause);
    let total: (i64,) = state.database
        .fetch_one_in_schema(&schema_name, &count_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get templates
    let templates_query = format!(
        "SELECT * FROM templates WHERE {} ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
        where_clause, param_count, param_count + 1
    );

    params.push(per_page.to_string());
    params.push(offset.to_string());

    let templates: Vec<Template> = state.database
        .fetch_all_in_schema(&schema_name, &templates_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let total_pages = ((total.0 as u32) + per_page - 1) / per_page;

    let response = PaginatedResponse {
        data: templates,
        meta: PaginationMeta {
            page,
            per_page,
            total: total.0 as u64,
            total_pages,
        },
    };

    Ok(Json(ApiResponse::success(response)))
}

pub async fn create_template_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    Json(create_req): Json<crate::models::CreateTemplateRequest>,
) -> Result<Json<ApiResponse<Template>>, StatusCode> {
    if !authenticated_user.can_create_campaigns() {
        return Err(StatusCode::FORBIDDEN);
    }

    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let template_id: (Uuid,) = state.database
        .fetch_one_in_schema(
            &schema_name,
            r#"
            INSERT INTO templates (
                name, html_content, text_content, category, is_default, is_locked, created_by
            ) VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id
            "#,
            (
                &create_req.name,
                &create_req.html_content,
                create_req.text_content.as_deref(),
                &create_req.category,
                create_req.is_default.unwrap_or(false),
                create_req.is_locked.unwrap_or(false),
                &authenticated_user.user.id,
            ),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let template: Template = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM templates WHERE id = $1",
            (template_id.0,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        template,
        "Template created successfully".to_string(),
    )))
}

pub async fn get_template_handler(
    State(state): State<AppState>,
    Path(template_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<Template>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let template: Template = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM templates WHERE id = $1",
            (template_id.parse::<Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success(template)))
}

pub async fn update_template_handler(
    State(state): State<AppState>,
    Path(template_id): Path<String>,
    authenticated_user: AuthenticatedUser,
    Json(update_req): Json<serde_json::Value>,
) -> Result<Json<ApiResponse<Template>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Check if user can edit this template (not locked or user is admin)
    let template: Template = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM templates WHERE id = $1",
            (template_id.parse::<Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    if template.is_locked && !authenticated_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Build dynamic update query
    let mut query = "UPDATE templates SET updated_at = NOW()".to_string();
    let mut params: Vec<String> = Vec::new();
    let mut param_count = 1;

    if let Some(name) = update_req.get("name").and_then(|v| v.as_str()) {
        query.push_str(&format!(", name = ${}", param_count));
        params.push(name.to_string());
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

    if let Some(category) = update_req.get("category").and_then(|v| v.as_str()) {
        query.push_str(&format!(", category = ${}", param_count));
        params.push(category.to_string());
        param_count += 1;
    }

    if let Some(is_default) = update_req.get("is_default").and_then(|v| v.as_bool()) {
        if authenticated_user.can_manage_organization() {
            query.push_str(&format!(", is_default = ${}", param_count));
            params.push(is_default.to_string());
            param_count += 1;
        }
    }

    if let Some(is_locked) = update_req.get("is_locked").and_then(|v| v.as_bool()) {
        if authenticated_user.can_manage_organization() {
            query.push_str(&format!(", is_locked = ${}", param_count));
            params.push(is_locked.to_string());
            param_count += 1;
        }
    }

    query.push_str(&format!(" WHERE id = ${} RETURNING *", param_count));
    params.push(template_id.clone());

    let updated_template: Template = state.database
        .fetch_one_in_schema(&schema_name, &query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        updated_template,
        "Template updated successfully".to_string(),
    )))
}

pub async fn delete_template_handler(
    State(state): State<AppState>,
    Path(template_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Check if user can delete this template
    let template: Template = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM templates WHERE id = $1",
            (template_id.parse::<Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    if template.is_locked && !authenticated_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    let mut args = sqlx::postgres::PgArguments::default();
    args.add(template_id.parse::<Uuid>().unwrap());

    let result = state.database
        .execute_in_schema_with_args(
            &schema_name,
            "DELETE FROM templates WHERE id = $1",
            args,
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(Json(ApiResponse::success_with_message(
        serde_json::json!({ "deleted": true }),
        "Template deleted successfully".to_string(),
    )))
}
