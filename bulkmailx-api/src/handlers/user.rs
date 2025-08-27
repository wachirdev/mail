use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};

use crate::{
    models::{ApiResponse, User},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

pub type UserProfile = User;

pub async fn get_user_handler(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<UserProfile>>, StatusCode> {
    // Check permissions
    if authenticated_user.user.id.to_string() != user_id &&
       !authenticated_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let user: UserProfile = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM users WHERE id = $1",
            (user_id.parse::<uuid::Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success(user)))
}

pub async fn update_user_handler(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Json(update_req): Json<serde_json::Value>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<UserProfile>>, StatusCode> {
    // Check permissions
    if authenticated_user.user.id.to_string() != user_id &&
       !authenticated_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Update user logic here
    let user: UserProfile = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM users WHERE id = $1",
            (user_id.parse::<uuid::Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success(user)))
}
