use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use argon2::{Argon2, PasswordHash, PasswordVerifier, PasswordHasher};
use argon2::password_hash::{rand_core::OsRng, SaltString};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde_json::json;
use chrono::{DateTime, Utc, Duration};

use crate::{
    models::{ApiResponse, LoginRequest, CreateUserRequest, AuthResponse, User, Organization},
    routes::AppState,
    middleware::auth::Claims,
};
use sqlx::Arguments;
use axum_extra::TypedHeader;
use axum_extra::headers::{Authorization, authorization::Bearer};
use jsonwebtoken::{decode, DecodingKey, Validation};
use uuid::Uuid;

pub async fn login_handler(
    State(state): State<AppState>,
    Json(login_req): Json<LoginRequest>,
) -> Result<Json<ApiResponse<AuthResponse>>, StatusCode> {
    // Find user in system.users table
    let system_user = match state.database.find_user_by_email(&login_req.email).await {
        Ok(Some(user)) => user,
        Ok(None) => return Err(StatusCode::UNAUTHORIZED),
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };

    let (user_id, password_hash, organization_id) = system_user;

    // Verify password
    let parsed_hash = PasswordHash::new(&password_hash).unwrap();
    let is_valid_password = Argon2::default()
        .verify_password(login_req.password.as_bytes(), &parsed_hash)
        .is_ok();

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
    let user_uuid = user_id.parse::<uuid::Uuid>().unwrap();
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(user_uuid);

    let user: User = state.database
        .fetch_one_in_schema_with_args(
            &schema_name,
            "SELECT * FROM users WHERE id = $1",
            args,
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
    let _ = state.database.update_last_login(&schema_name, &user_id).await;

    let auth_response = AuthResponse {
        token,
        user,
        organization,
        expires_at: expiration,
    };

    Ok(Json(ApiResponse::success(auth_response)))
}

pub async fn register_handler(
    State(state): State<AppState>,
    Json(register_req): Json<CreateUserRequest>,
) -> Result<Json<ApiResponse<User>>, StatusCode> {
    // Validate request
    if register_req.email.trim().is_empty() || register_req.password.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    // Check if user already exists
    let existing_user = state.database.find_user_by_email(&register_req.email).await;
    match existing_user {
        Ok(Some(_)) => return Err(StatusCode::CONFLICT),
        Ok(None) => {},
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    }

    // Determine organization ID: allow UUID, domain, schema_name, or name
    let organization_input = match &register_req.organization_id {
        Some(org) => org.clone(),
        None => return Err(StatusCode::BAD_REQUEST),
    };

    // Resolve to a valid organization UUID string, or create the org if not found
    let organization_id = if Uuid::parse_str(&organization_input).is_ok() {
        organization_input
    } else {
        // Try lookup by domain, schema_name, or name
        let found: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM system.organizations WHERE domain = $1 OR schema_name = $1 OR name = $1 LIMIT 1"
        )
        .bind(&organization_input)
        .fetch_optional(&state.database.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        if let Some(id) = found { id.to_string() } else {
            // Create organization on-the-fly for self-serve signup
            // Derive domain: use input if it looks like a domain, else <slug>.bulkmailx.local
            fn slugify(s: &str) -> String {
                let mut out = String::with_capacity(s.len());
                for ch in s.chars() {
                    if ch.is_ascii_alphanumeric() { out.push(ch.to_ascii_lowercase()); }
                    else { out.push('-'); }
                }
                // collapse repeated '-'
                let mut collapsed = String::with_capacity(out.len());
                let mut prev_dash = false;
                for ch in out.chars() {
                    if ch == '-' { if !prev_dash { collapsed.push(ch); prev_dash = true; } }
                    else { collapsed.push(ch); prev_dash = false; }
                }
                collapsed.trim_matches('-').to_string()
            }

            let looks_like_domain = organization_input.contains('.') && !organization_input.contains(' ');
            let domain = if looks_like_domain {
                organization_input.to_lowercase()
            } else {
                format!("{}.bulkmailx.local", slugify(&organization_input))
            };

            // Use a neutral admin email so we don't conflict with the registering user in org schema
            let admin_email = format!("admin@{}", domain);
            let admin_first = Some("Admin");
            let admin_last = Some("User");

            let created_org_id = state
                .database
                .create_organization(&organization_input, &domain, &admin_email, admin_first, admin_last)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

            created_org_id
        }
    };

    // Validate organization exists
    let org_valid = state.database.validate_organization(&organization_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !org_valid {
        return Err(StatusCode::BAD_REQUEST);
    }

    // Hash password
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let password_hash = argon2
        .hash_password(register_req.password.as_bytes(), &salt)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .to_string();

    // Create user in system.users table
    let user_id = state.database.create_system_user(
        &register_req.email,
        &password_hash,
        register_req.first_name.as_deref(),
        register_req.last_name.as_deref(),
        &organization_id,
    )
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get organization schema name
    let schema_name = state.database.get_schema_for_organization(&organization_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Create user in organization schema
    state.database.create_organization_user(
        &schema_name,
        &user_id,
        &register_req.email,
        register_req.first_name.as_deref(),
        register_req.last_name.as_deref(),
        "marketer",
    )
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Return the created user (fetch from organization schema)
    let user_uuid = user_id.parse::<uuid::Uuid>().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut user_args = sqlx::postgres::PgArguments::default();
    user_args.add(user_uuid);

    let user: User = state.database.fetch_one_in_schema_with_args(
        &schema_name,
        "SELECT * FROM users WHERE id = $1",
        user_args,
    )
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success(user)))
}

pub async fn me_handler(
    State(state): State<AppState>,
    TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    // Decode JWT
    let token = bearer.token();
    let decoding_key = DecodingKey::from_secret(state.config.jwt_secret.as_bytes());
    let validation = Validation::new(Algorithm::HS256);
    let token_data = decode::<Claims>(token, &decoding_key, &validation)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    let claims = token_data.claims;

    // Validate organization exists
    let organization = state.database
        .get_organization(&claims.org)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    // Get user from org schema
    let schema_name = state.database
        .get_schema_for_organization(&claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let user_uuid = claims.sub.parse::<uuid::Uuid>().map_err(|_| StatusCode::UNAUTHORIZED)?;
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(user_uuid);
    let user: User = state.database
        .fetch_one_in_schema_with_args(&schema_name, "SELECT * FROM users WHERE id = $1", args)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    let data = json!({
        "user": user,
        "organization": organization,
        "permissions": {
            "is_super_admin": matches!(claims.role, crate::models::UserRole::SuperAdmin),
            "can_manage_organization": matches!(claims.role, crate::models::UserRole::SuperAdmin | crate::models::UserRole::AdminTier1 | crate::models::UserRole::OrganizationAdmin),
            "can_create_campaigns": !matches!(claims.role, crate::models::UserRole::Viewer)
        }
    });
    Ok(Json(ApiResponse::success(data)))
}

pub async fn logout_handler() -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let response = json!({ "message": "Logged out" });
    Ok(Json(ApiResponse::success(response)))
}
