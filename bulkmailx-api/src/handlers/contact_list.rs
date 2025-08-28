use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;
use sqlx::Arguments;

use crate::{
    models::{ApiResponse, ContactList, PaginatedResponse, PaginationMeta},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

#[derive(Deserialize)]
pub struct ContactListQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub search: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize, Validate)]
pub struct CreateContactListRequest {
    #[validate(length(min = 1, max = 255))]
    pub name: String,
    pub description: Option<String>,
}

pub async fn list_contact_lists_handler(
    State(state): State<AppState>,
    Query(query): Query<ContactListQuery>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<PaginatedResponse<ContactList>>>, StatusCode> {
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

    if let Some(search) = &query.search {
        where_clause.push_str(&format!(" AND (name ILIKE ${} OR description ILIKE ${})", param_count, param_count + 1));
        params.push(format!("%{}%", search));
        params.push(format!("%{}%", search));
        param_count += 2;
    }

    // Get total count
    let count_query = format!("SELECT COUNT(*) FROM contact_lists WHERE {}", where_clause);
    let total: (i64,) = state.database
        .fetch_one_in_schema(&schema_name, &count_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get contact lists
    let lists_query = format!(
        "SELECT * FROM contact_lists WHERE {} ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
        where_clause, param_count, param_count + 1
    );

    params.push(per_page.to_string());
    params.push(offset.to_string());

    let contact_lists: Vec<ContactList> = state.database
        .fetch_all_in_schema(&schema_name, &lists_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let total_pages = ((total.0 as u32) + per_page - 1) / per_page;

    let response = PaginatedResponse {
        data: contact_lists,
        meta: PaginationMeta {
            page,
            per_page,
            total: total.0 as u64,
            total_pages,
        },
    };

    Ok(Json(ApiResponse::success(response)))
}

pub async fn create_contact_list_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    Json(create_req): Json<CreateContactListRequest>,
) -> Result<Json<ApiResponse<ContactList>>, StatusCode> {
    if let Err(_) = create_req.validate() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let list_id: (Uuid,) = state.database
        .fetch_one_in_schema(
            &schema_name,
            r#"
            INSERT INTO contact_lists (name, description, created_by)
            VALUES ($1, $2, $3)
            RETURNING id
            "#,
            (
                &create_req.name,
                create_req.description.as_deref(),
                &authenticated_user.user.id,
            ),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let contact_list: ContactList = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM contact_lists WHERE id = $1",
            (list_id.0,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        contact_list,
        "Contact list created successfully".to_string(),
    )))
}

pub async fn get_contact_list_handler(
    State(state): State<AppState>,
    Path(list_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<ContactList>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let contact_list: ContactList = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM contact_lists WHERE id = $1",
            (list_id.parse::<Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success(contact_list)))
}

pub async fn update_contact_list_handler(
    State(state): State<AppState>,
    Path(list_id): Path<String>,
    authenticated_user: AuthenticatedUser,
    Json(update_req): Json<serde_json::Value>,
) -> Result<Json<ApiResponse<ContactList>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Build dynamic update query
    let mut query = "UPDATE contact_lists SET updated_at = NOW()".to_string();
    let mut params: Vec<String> = Vec::new();
    let mut param_count = 1;

    if let Some(name) = update_req.get("name").and_then(|v| v.as_str()) {
        if !name.is_empty() {
            query.push_str(&format!(", name = ${}", param_count));
            params.push(name.to_string());
            param_count += 1;
        }
    }

    if let Some(description) = update_req.get("description").and_then(|v| v.as_str()) {
        query.push_str(&format!(", description = ${}", param_count));
        params.push(description.to_string());
        param_count += 1;
    }

    query.push_str(&format!(" WHERE id = ${} RETURNING *", param_count));
    params.push(list_id.clone());

    let contact_list: ContactList = state.database
        .fetch_one_in_schema(&schema_name, &query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        contact_list,
        "Contact list updated successfully".to_string(),
    )))
}

pub async fn delete_contact_list_handler(
    State(state): State<AppState>,
    Path(list_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut args = sqlx::postgres::PgArguments::default();
    args.add(list_id.parse::<Uuid>().unwrap());

    let result = state.database
        .execute_in_schema_with_args(
            &schema_name,
            "DELETE FROM contact_lists WHERE id = $1",
            args,
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(Json(ApiResponse::success_with_message(
        serde_json::json!({ "deleted": true }),
        "Contact list deleted successfully".to_string(),
    )))
}
