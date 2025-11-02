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
) -> Result<Json<ApiResponse<AuthResponse>>, (StatusCode, Json<ApiResponse<String>>)> {
    tracing::info!("Login attempt for email: {}", login_req.email);
    
    // Find user in system.users table
    let system_user = match state.database.find_user_by_email(&login_req.email).await {
        Ok(Some(user)) => {
            tracing::info!("User found: {}", login_req.email);
            user
        },
        Ok(None) => {
            tracing::warn!("Login failed: User not found - {}", login_req.email);
            return Err((
                StatusCode::UNAUTHORIZED,
                Json(ApiResponse::error("Invalid email or password".to_string()))
            ));
        },
        Err(e) => {
            tracing::error!("Database error finding user: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Database error occurred".to_string()))
            ));
        }
    };

    let (user_id, password_hash, organization_id) = system_user;

    // Verify password
    let parsed_hash = match PasswordHash::new(&password_hash) {
        Ok(hash) => hash,
        Err(e) => {
            tracing::error!("Invalid password hash format: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Invalid password hash".to_string()))
            ));
        }
    };
    
    let is_valid_password = Argon2::default()
        .verify_password(login_req.password.as_bytes(), &parsed_hash)
        .is_ok();

    if !is_valid_password {
        tracing::warn!("Login failed: Invalid password for user {}", login_req.email);
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ApiResponse::error("Invalid email or password".to_string()))
        ));
    }

    // Get organization details
    let organization = match state.database.get_organization(&organization_id).await {
        Ok(org) => org,
        Err(e) => {
            tracing::error!("Failed to get organization {}: {:?}", organization_id, e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Failed to retrieve organization".to_string()))
            ));
        }
    };

    // Get schema name for the organization
    let schema_name = match state.database.get_schema_for_organization(&organization_id).await {
        Ok(schema) => schema,
        Err(e) => {
            tracing::error!("Failed to get schema for organization {}: {:?}", organization_id, e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Failed to retrieve organization schema".to_string()))
            ));
        }
    };

    // Get user details from organization schema
    let user_uuid = match user_id.parse::<uuid::Uuid>() {
        Ok(uuid) => uuid,
        Err(e) => {
            tracing::error!("Invalid user UUID {}: {:?}", user_id, e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Invalid user ID format".to_string()))
            ));
        }
    };
    let mut args = sqlx::postgres::PgArguments::default();
    args.add(user_uuid);

    let user: User = match state.database
        .fetch_one_in_schema_with_args(
            &schema_name,
            "SELECT * FROM users WHERE id = $1",
            args,
        )
        .await {
        Ok(user) => user,
        Err(e) => {
            tracing::error!("Failed to fetch user from org schema: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Failed to retrieve user details".to_string()))
            ));
        }
    };

    // Check if user is active
    if user.status != "active" {
        tracing::warn!("Login attempt for inactive user: {}", login_req.email);
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ApiResponse::error("User account is not active".to_string()))
        ));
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
    let token = match encode(&header, &claims, &encoding_key) {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to generate JWT token: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Failed to generate authentication token".to_string()))
            ));
        }
    };

    // Update last login
    let _ = state.database.update_last_login(&schema_name, &user_id).await;

    tracing::info!("Login successful for user: {}", login_req.email);
    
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
) -> Result<Json<ApiResponse<serde_json::Value>>, (StatusCode, Json<ApiResponse<String>>)> {
    tracing::info!("Registration attempt for email: {}", register_req.email);
    
    // Validate request
    if register_req.email.trim().is_empty() || register_req.password.trim().is_empty() {
        tracing::warn!("Registration failed: Empty email or password");
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiResponse::error("Email and password are required".to_string()))
        ));
    }

    // Check if user already exists
    let existing_user = state.database.find_user_by_email(&register_req.email).await;
    match existing_user {
        Ok(Some(_)) => {
            tracing::warn!("Registration failed: User already exists - {}", register_req.email);
            return Err((
                StatusCode::CONFLICT,
                Json(ApiResponse::error("User with this email already exists".to_string()))
            ));
        },
        Ok(None) => {},
        Err(e) => {
            tracing::error!("Database error checking existing user: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Database error occurred".to_string()))
            ));
        }
    }

    // Determine organization ID: allow UUID, domain, schema_name, or name
    let organization_input = match &register_req.organization_id {
        Some(org) => org.clone(),
        None => {
            tracing::warn!("Registration failed: No organization provided");
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ApiResponse::error("Organization ID is required".to_string()))
            ));
        }
    };

    // Resolve to a valid organization UUID string, or create the org if not found
    let organization_id = if Uuid::parse_str(&organization_input).is_ok() {
        organization_input
    } else {
        // Try lookup by domain, schema_name, or name
        let found: Option<Uuid> = match sqlx::query_scalar(
            "SELECT id FROM system.organizations WHERE domain = $1 OR schema_name = $1 OR name = $1 LIMIT 1"
        )
        .bind(&organization_input)
        .fetch_optional(&state.database.pool)
        .await {
            Ok(result) => result,
            Err(e) => {
                tracing::error!("Database error looking up organization: {:?}", e);
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiResponse::error("Failed to look up organization".to_string()))
                ));
            }
        };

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

            tracing::info!("Creating new organization: {}", organization_input);
            let created_org_id = match state
                .database
                .create_organization(&organization_input, &domain, &admin_email, admin_first, admin_last)
                .await {
                Ok(id) => {
                    tracing::info!("Organization created successfully: {}", id);
                    id
                },
                Err(e) => {
                    tracing::error!("Failed to create organization: {:?}", e);
                    return Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(ApiResponse::error(format!("Failed to create organization: {}", e)))
                    ));
                }
            };

            created_org_id
        }
    };

    // Validate organization exists
    let org_valid = match state.database.validate_organization(&organization_id).await {
        Ok(valid) => valid,
        Err(e) => {
            tracing::error!("Failed to validate organization: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Failed to validate organization".to_string()))
            ));
        }
    };

    if !org_valid {
        tracing::warn!("Registration failed: Invalid organization {}", organization_id);
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiResponse::error("Invalid organization".to_string()))
        ));
    }

    // Hash password
    tracing::debug!("Hashing password for user: {}", register_req.email);
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let password_hash = match argon2.hash_password(register_req.password.as_bytes(), &salt) {
        Ok(hash) => hash.to_string(),
        Err(e) => {
            tracing::error!("Failed to hash password: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Failed to hash password".to_string()))
            ));
        }
    };

    // Create user in system.users table
    tracing::info!("Creating system user: {}", register_req.email);
    let user_id = match state.database.create_system_user(
        &register_req.email,
        &password_hash,
        register_req.first_name.as_deref(),
        register_req.last_name.as_deref(),
        &organization_id,
    )
    .await {
        Ok(id) => {
            tracing::info!("System user created: {}", id);
            id
        },
        Err(e) => {
            tracing::error!("Failed to create system user: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error(format!("Failed to create user: {}", e)))
            ));
        }
    };

    // Get organization schema name
    let schema_name = match state.database.get_schema_for_organization(&organization_id).await {
        Ok(schema) => schema,
        Err(e) => {
            tracing::error!("Failed to get organization schema: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error("Failed to get organization schema".to_string()))
            ));
        }
    };

    // Create user in organization schema
    tracing::info!("Creating organization user in schema: {}", schema_name);
    match state.database.create_organization_user(
        &schema_name,
        &user_id,
        &register_req.email,
        register_req.first_name.as_deref(),
        register_req.last_name.as_deref(),
        "marketer",
    )
    .await {
        Ok(_) => tracing::info!("Organization user created successfully"),
        Err(e) => {
            tracing::error!("Failed to create organization user: {:?}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiResponse::error(format!("Failed to create organization user: {}", e)))
            ));
        }
    };

    tracing::info!("Registration successful for user: {}", register_req.email);
    
    let response = json!({
        "message": "Registration successful. Please login to continue.",
        "user_id": user_id,
        "email": register_req.email,
        "organization_id": organization_id
    });
    
    Ok(Json(ApiResponse::success(response)))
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
            "is_super_admin": claims.role == "super_admin",
            "can_manage_organization": matches!(claims.role.as_str(), "super_admin" | "admin_tier_1" | "organization_admin"),
            "can_create_campaigns": claims.role != "viewer"
        }
    });
    Ok(Json(ApiResponse::success(data)))
}

pub async fn logout_handler() -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let response = json!({ "message": "Logged out" });
    Ok(Json(ApiResponse::success(response)))
}
