use axum::{
    extract::{Request, State},
    http::{header, StatusCode},
    middleware::Next,
    response::Response,
};
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

use crate::{
    models::{User, Organization, UserRole},
    routes::AppState,
};

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String, // user ID
    pub org: String, // organization ID
    pub role: UserRole,
    pub exp: i64,
    pub iat: i64,
}

#[derive(Clone)]
pub struct AuthenticatedUser {
    pub user: User,
    pub organization: Organization,
    pub claims: Claims,
}

impl AuthenticatedUser {
    pub fn is_super_admin(&self) -> bool {
        matches!(self.claims.role, UserRole::SuperAdmin)
    }

    pub fn is_admin_tier_1(&self) -> bool {
        matches!(self.claims.role, UserRole::SuperAdmin | UserRole::AdminTier1)
    }

    pub fn can_manage_organization(&self) -> bool {
        matches!(self.claims.role, UserRole::SuperAdmin | UserRole::AdminTier1 | UserRole::OrganizationAdmin)
    }

    pub fn can_create_campaigns(&self) -> bool {
        !matches!(self.claims.role, UserRole::Viewer)
    }
}

pub async fn auth_middleware(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let auth_header = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.strip_prefix("Bearer "));

    let token = match auth_header {
        Some(token) => token,
        None => return Err(StatusCode::UNAUTHORIZED),
    };

    // Decode and validate JWT
    let decoding_key = DecodingKey::from_secret(state.config.jwt_secret.as_bytes());
    let validation = Validation::new(Algorithm::HS256);

    let token_data = match decode::<Claims>(token, &decoding_key, &validation) {
        Ok(data) => data,
        Err(_) => return Err(StatusCode::UNAUTHORIZED),
    };

    let claims = token_data.claims;

    // Check if token is expired
    let now = Utc::now().timestamp();
    if claims.exp < now {
        return Err(StatusCode::UNAUTHORIZED);
    }

    // Validate organization exists and is active
    let organization_valid = state.database
        .validate_organization(&claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !organization_valid {
        return Err(StatusCode::UNAUTHORIZED);
    }

    // Get organization details
    let organization = state.database
        .get_organization(&claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get user details from the appropriate schema
    let schema_name = state.database
        .get_schema_for_organization(&claims.org)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let user: User = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM users WHERE id = $1",
            (claims.sub.parse::<uuid::Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Check if user is active
    if !matches!(user.status, crate::models::UserStatus::Active) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    // Create authenticated user context
    let auth_user = AuthenticatedUser {
        user,
        organization,
        claims,
    };

    // Insert into request extensions
    request.extensions_mut().insert(auth_user);

    Ok(next.run(request).await)
}
