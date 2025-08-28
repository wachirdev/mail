use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use validator::Validate;
use argon2::{Argon2, PasswordHasher};
use argon2::password_hash::{rand_core::OsRng, SaltString};

use crate::{
    models::{ApiResponse, CreateOrganizationRequest, Organization},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

pub async fn create_organization_handler(
    State(state): State<AppState>,
    Json(create_req): Json<CreateOrganizationRequest>,
) -> Result<Json<ApiResponse<Organization>>, StatusCode> {
    // Validate request
    if let Err(_) = create_req.validate() {
        return Err(StatusCode::BAD_REQUEST);
    }

    // Create the organization
    let organization_id = state.database
        .create_organization(
            &create_req.name,
            &create_req.domain,
            &create_req.admin_email,
            create_req.admin_first_name.as_deref(),
            create_req.admin_last_name.as_deref(),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get the created organization details
    let organization = state.database
        .get_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        organization,
        "Organization created successfully".to_string(),
    )))
}

pub async fn get_organization_handler(
    State(state): State<AppState>,
    Path(organization_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<Organization>>, StatusCode> {
    // Check if user has permission to view this organization
    if !authenticated_user.is_super_admin() &&
       !authenticated_user.is_admin_tier_1() &&
       authenticated_user.organization.id.to_string() != organization_id {
        return Err(StatusCode::FORBIDDEN);
    }

    let organization = state.database
        .get_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success(organization)))
}

pub async fn update_organization_handler(
    State(state): State<AppState>,
    Path(organization_id): Path<String>,
    authenticated_user: AuthenticatedUser,
    Json(update_req): Json<serde_json::Value>,
) -> Result<Json<ApiResponse<Organization>>, StatusCode> {
    // Check if user has permission to update this organization
    if !authenticated_user.is_super_admin() &&
       !authenticated_user.is_admin_tier_1() &&
       authenticated_user.organization.id.to_string() != organization_id {
        return Err(StatusCode::FORBIDDEN);
    }

    // Build dynamic update query based on provided fields
    let mut query = "UPDATE system.organizations SET updated_at = NOW()".to_string();
    let mut param_count = 1;
    let mut params: Vec<String> = Vec::new();

    if let Some(name) = update_req.get("name").and_then(|v| v.as_str()) {
        query.push_str(&format!(", name = ${}", param_count));
        params.push(name.to_string());
        param_count += 1;
    }

    if let Some(primary_color) = update_req.get("primary_color").and_then(|v| v.as_str()) {
        query.push_str(&format!(", primary_color = ${}", param_count));
        params.push(primary_color.to_string());
        param_count += 1;
    }

    if let Some(secondary_color) = update_req.get("secondary_color").and_then(|v| v.as_str()) {
        query.push_str(&format!(", secondary_color = ${}", param_count));
        params.push(secondary_color.to_string());
        param_count += 1;
    }

    query.push_str(&format!(" WHERE id = ${} RETURNING *", param_count));
    params.push(organization_id.clone());

    // NOTE: Parameter binding with dynamic fields is not fully implemented yet.
    // For now, return the current organization details to keep the handler compiling.
    let organization = state.database
        .get_organization(&params.last().cloned().unwrap_or(organization_id.clone()))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        organization,
        "Organization update acknowledged (not yet persisted)".to_string(),
    )))
}

pub async fn get_organization_users_handler(
    State(state): State<AppState>,
    Path(organization_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<Vec<super::user::UserProfile>>>, StatusCode> {
    // Check if user has permission to view organization users
    if !authenticated_user.is_super_admin() &&
       !authenticated_user.is_admin_tier_1() &&
       authenticated_user.organization.id.to_string() != organization_id {
        return Err(StatusCode::FORBIDDEN);
    }

    let schema_name = state.database
        .get_schema_for_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let users = state.database
        .fetch_all_in_schema(
            &schema_name,
            "SELECT * FROM users ORDER BY created_at DESC",
            (),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success(users)))
}

pub async fn create_organization_user_handler(
    State(state): State<AppState>,
    Path(organization_id): Path<String>,
    authenticated_user: AuthenticatedUser,
    Json(create_req): Json<crate::models::CreateUserRequest>,
) -> Result<Json<ApiResponse<super::user::UserProfile>>, StatusCode> {
    // Check if user has permission to create organization users
    if !authenticated_user.can_manage_organization() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Validate organization access
    if authenticated_user.organization.id.to_string() != organization_id &&
       !authenticated_user.is_super_admin() &&
       !authenticated_user.is_admin_tier_1() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Validate request
    if let Err(_) = create_req.validate() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let schema_name = state.database
        .get_schema_for_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Hash password (argon2)
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let password_hash = argon2
        .hash_password(create_req.password.as_bytes(), &salt)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .to_string();

    // Create user in organization schema
    let user_id: (uuid::Uuid,) = state.database
        .fetch_one_in_schema(
            &schema_name,
            "INSERT INTO users (email, password_hash, first_name, last_name, role, email_verified) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
            (
                &create_req.email,
                &password_hash,
                create_req.first_name.as_deref(),
                create_req.last_name.as_deref(),
                "marketer",
                false, // email not verified yet
            ),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get created user
    let user: super::user::UserProfile = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM users WHERE id = $1",
            (user_id.0,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        user,
        "User created successfully".to_string(),
    )))
}
