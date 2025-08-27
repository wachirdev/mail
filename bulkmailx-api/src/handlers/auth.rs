use axum::{
    extract::{Request, State},
    http::StatusCode,
    response::Json,
};
use argon2::Config;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde_json::json;
use chrono::{DateTime, Utc, Duration};

use crate::{
    models::{ApiResponse, LoginRequest, AuthResponse, User, Organization, Claims},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

pub async fn login_handler(
    State(state): State<AppState>,
    Json(login_req): Json<LoginRequest>,
) -> Result<Json<ApiResponse<AuthResponse>>, StatusCode> {
    // Find user in system.users table
    let system_user: (String, String, String) = match sqlx::query_as(
        "SELECT id, password_hash, organization_id FROM system.users WHERE email = $1"
    )
    .bind(&login_req.email)
    .fetch_one(&state.database.pool)
    .await {
        Ok(user) => user,
        Err(_) => return Err(StatusCode::UNAUTHORIZED),
    };

    let (user_id, password_hash, organization_id) = system_user;

    // Verify password
    let config = Config::default();
    let is_valid_password = argon2::verify_encoded(&password_hash, login_req.password.as_bytes())
        .unwrap_or(false);

    if !is_valid_password {
        return Err(StatusCode::UNAUTHORIZED);
    }

    // Get organization details
    let organization = state.database
        .get_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get schema name for the organization
    let schema_name = state.database
        .get_schema_for_organization(&organization_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get user details from organization schema
    let user: User = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM users WHERE id = $1",
            (user_id.parse::<uuid::Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Check if user is active
    if !matches!(user.status, crate::models::UserStatus::Active) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    // Generate JWT token
    let expiration = Utc::now() + Duration::seconds(state.config.jwt_expiration);
    let claims = Claims {
        sub: user.id.to_string(),
        org: organization.id.to_string(),
        role: user.role.clone(),
        exp: expiration.timestamp(),
        iat: Utc::now().timestamp(),
    };

    let header = Header::new(Algorithm::HS256);
    let encoding_key = EncodingKey::from_secret(state.config.jwt_secret.as_bytes());
    let token = encode(&header, &claims, &encoding_key)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Update last login
    let _ = state.database
        .execute_in_schema(
            &schema_name,
            "UPDATE users SET last_login_at = $1 WHERE id = $2",
            (Utc::now(), user.id),
        )
        .await;

    let auth_response = AuthResponse {
        token,
        user,
        organization,
        expires_at: expiration,
    };

    Ok(Json(ApiResponse::success(auth_response)))
}

pub async fn me_handler(
    authenticated_user: AuthenticatedUser,
) -> Json<ApiResponse<serde_json::Value>> {
    let user_data = json!({
        "user": authenticated_user.user,
        "organization": authenticated_user.organization,
        "permissions": {
            "is_super_admin": authenticated_user.is_super_admin(),
            "is_admin_tier_1": authenticated_user.is_admin_tier_1(),
            "can_manage_organization": authenticated_user.can_manage_organization(),
            "can_create_campaigns": authenticated_user.can_create_campaigns()
        }
    });

    Json(ApiResponse::success(user_data))
}

pub async fn logout_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
) -> Json<ApiResponse<serde_json::Value>> {
    // In a real implementation, you might want to blacklist the token
    // For now, we'll just return success as the client should discard the token

    let response_data = json!({
        "message": "Successfully logged out",
        "user_id": authenticated_user.user.id
    });

    Json(ApiResponse::success(response_data))
}
