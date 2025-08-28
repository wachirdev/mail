use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use axum_extra::extract::Multipart;
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;
use sqlx::Arguments;

use crate::{
    models::{ApiResponse, Contact, CreateContactRequest, PaginatedResponse, PaginationMeta},
    routes::AppState,
    middleware::auth::AuthenticatedUser,
};

#[derive(Deserialize)]
pub struct ContactQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub list_id: Option<Uuid>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub tag: Option<String>,
}

pub async fn list_contacts_handler(
    State(state): State<AppState>,
    Query(query): Query<ContactQuery>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<PaginatedResponse<Contact>>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let page = query.page.unwrap_or(1);
    let per_page = query.per_page.unwrap_or(50);
    let offset = (page - 1) * per_page;

    let mut where_clause = "1=1".to_string();
    let mut params: Vec<String> = Vec::new();
    let mut param_count = 1;

    if let Some(list_id) = query.list_id {
        where_clause.push_str(&format!(" AND list_id = ${}", param_count));
        params.push(list_id.to_string());
        param_count += 1;
    }

    if let Some(search) = &query.search {
        where_clause.push_str(&format!(" AND (email ILIKE ${} OR first_name ILIKE ${} OR last_name ILIKE ${} OR company ILIKE ${})",
                                      param_count, param_count + 1, param_count + 2, param_count + 3));
        let search_pattern = format!("%{}%", search);
        params.push(search_pattern.clone());
        params.push(search_pattern.clone());
        params.push(search_pattern.clone());
        params.push(search_pattern);
        param_count += 4;
    }

    if let Some(status) = &query.status {
        where_clause.push_str(&format!(" AND status = ${}", param_count));
        params.push(status.clone());
        param_count += 1;
    }

    if let Some(tag) = &query.tag {
        where_clause.push_str(&format!(" AND ${} = ANY(tags)", param_count));
        params.push(tag.clone());
        param_count += 1;
    }

    // Get total count
    let count_query = format!("SELECT COUNT(*) FROM contacts WHERE {}", where_clause);
    let total: (i64,) = state.database
        .fetch_one_in_schema(&schema_name, &count_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Get contacts
    let contacts_query = format!(
        "SELECT * FROM contacts WHERE {} ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
        where_clause, param_count, param_count + 1
    );

    params.push(per_page.to_string());
    params.push(offset.to_string());

    let contacts: Vec<Contact> = state.database
        .fetch_all_in_schema(&schema_name, &contacts_query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let total_pages = ((total.0 as u32) + per_page - 1) / per_page;

    let response = PaginatedResponse {
        data: contacts,
        meta: PaginationMeta {
            page,
            per_page,
            total: total.0 as u64,
            total_pages,
        },
    };

    Ok(Json(ApiResponse::success(response)))
}

pub async fn create_contact_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    Json(create_req): Json<CreateContactRequest>,
) -> Result<Json<ApiResponse<Contact>>, StatusCode> {
    if let Err(_) = create_req.validate() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Check if contact already exists
    let existing: Option<(Uuid,)> = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT id FROM contacts WHERE email = $1",
            (&create_req.email,),
        )
        .await
        .ok();

    if existing.is_some() {
        return Err(StatusCode::CONFLICT);
    }

    let contact_id: (Uuid,) = state.database
        .fetch_one_in_schema(
            &schema_name,
            r#"
            INSERT INTO contacts (
                email, first_name, last_name, company, job_title, tags, custom_fields, list_id
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING id
            "#,
            (
                &create_req.email,
                create_req.first_name.as_deref(),
                create_req.last_name.as_deref(),
                create_req.company.as_deref(),
                create_req.job_title.as_deref(),
                create_req.tags.as_ref(),
                create_req.custom_fields.as_ref(),
                create_req.list_id,
            ),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let contact: Contact = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM contacts WHERE id = $1",
            (contact_id.0,),
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        contact,
        "Contact created successfully".to_string(),
    )))
}

pub async fn get_contact_handler(
    State(state): State<AppState>,
    Path(contact_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<Contact>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let contact: Contact = state.database
        .fetch_one_in_schema(
            &schema_name,
            "SELECT * FROM contacts WHERE id = $1",
            (contact_id.parse::<Uuid>().unwrap(),),
        )
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::success(contact)))
}

// Contact management handlers
pub async fn import_contacts_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    mut multipart: Multipart,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.can_manage_contacts() {
        return Err(StatusCode::FORBIDDEN);
    }

    let mut csv_data = Vec::new();
    let mut list_id: Option<Uuid> = None;
    let mut skip_duplicates = false;
    let mut update_existing = false;

    while let Some(field) = multipart.next_field().await.map_err(|_| StatusCode::BAD_REQUEST)? {
        let name = field.name().unwrap_or("").to_string();

        match name.as_str() {
            "csv_file" => {
                csv_data = field.bytes().await.unwrap_or_default().to_vec();
            }
            "list_id" => {
                match field.text().await {
                    Ok(text) => {
                        if let Ok(uuid) = uuid::Uuid::parse_str(&text) {
                            list_id = Some(uuid);
                        }
                    }
                    Err(_) => {}
                }
            }
            "skip_duplicates" => {
                match field.text().await {
                    Ok(text) => skip_duplicates = text == "true",
                    Err(_) => {}
                }
            }
            "update_existing" => {
                match field.text().await {
                    Ok(text) => update_existing = text == "true",
                    Err(_) => {}
                }
            }
            _ => {}
        }
    }

    if csv_data.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let options = crate::services::contact::ImportOptions {
        skip_duplicates,
        update_existing,
    };

    let import_options = crate::services::contact::ContactImportOptions {
        skip_duplicates: options.skip_duplicates,
        update_existing: options.update_existing,
        custom_fields: Some(std::collections::HashMap::new()),
        list_id: None,
        tags: Some(vec![]),
    };

    match state.contact_service.import_contacts_csv(
        &csv_data,
        import_options,
        &authenticated_user.organization.id.to_string(),
        authenticated_user.user.id
    ).await {
        Ok(result) => {
            let response = serde_json::json!({
                "total_processed": result.total_processed,
                "successfully_imported": result.successfully_imported,
                "duplicates_skipped": result.duplicates_skipped,
                "errors": result.errors,
                "invalid_emails": result.invalid_emails
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            let error_response = serde_json::json!({
                "error": e.to_string()
            });
            Ok(Json(ApiResponse::error(error_response.to_string())))
        }
    }
}

pub async fn export_contacts_handler(
    State(state): State<AppState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
    authenticated_user: AuthenticatedUser,
) -> Result<axum::response::Response, StatusCode> {
    if !authenticated_user.can_manage_contacts() {
        return Err(StatusCode::FORBIDDEN);
    }

    let list_id = params.get("list_id")
        .and_then(|s| uuid::Uuid::parse_str(s).ok());
    let status = params.get("status").cloned();

    match state.contact_service.export_contacts_csv(
        &authenticated_user.organization.id.to_string(),
        list_id,
        status
    ).await {
        Ok(csv_data) => {
            let response = axum::response::Response::builder()
                .header("Content-Type", "text/csv")
                .header("Content-Disposition", "attachment; filename=\"contacts.csv\"")
                .body(axum::body::Body::from(csv_data))
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(response)
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

pub async fn contact_stats_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.can_view_contacts() {
        return Err(StatusCode::FORBIDDEN);
    }

    match state.contact_service.get_contact_stats(&authenticated_user.organization.id.to_string()).await {
        Ok(stats) => {
            let response = serde_json::json!({
                "total_contacts": stats.total_contacts,
                "active_contacts": stats.active_contacts,
                "unsubscribed_contacts": stats.unsubscribed_contacts,
                "bounced_contacts": stats.bounced_contacts,
                "total_lists": stats.total_lists
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

pub async fn segment_contacts_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    Json(segment_req): Json<serde_json::Value>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.can_manage_contacts() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Extract segmentation criteria from request (aligned with ContactSegmentationCriteria)
    let criteria = crate::services::contact::ContactSegmentationCriteria {
        status: segment_req
            .get("status")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        list_id: segment_req
            .get("list_id")
            .and_then(|v| v.as_str())
            .and_then(|s| uuid::Uuid::parse_str(s).ok()),
        tag: segment_req
            .get("tag")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                // fallback: first element of `tags` array if provided
                segment_req
                    .get("tags")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            }),
        custom_field: segment_req
            .get("custom_field")
            .and_then(|v| v.as_object())
            .and_then(|obj| obj.iter().next().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))),
        subscribed_after: segment_req
            .get("subscribed_after")
            .and_then(|v| v.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc)),
        subscribed_before: segment_req
            .get("subscribed_before")
            .and_then(|v| v.as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc)),
    };

    match state
        .contact_service
        .segment_contacts(&authenticated_user.organization.id.to_string(), criteria)
        .await
    {
        Ok(contacts) => {
            let response = serde_json::json!({
                "total_contacts": contacts.len(),
                "contacts": contacts
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

pub async fn bulk_update_contacts_handler(
    State(state): State<AppState>,
    authenticated_user: AuthenticatedUser,
    Json(update_req): Json<serde_json::Value>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    if !authenticated_user.can_manage_contacts() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Extract update criteria and new values
    let contact_ids: Vec<uuid::Uuid> = update_req.get("contact_ids")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr
                .iter()
                .filter_map(|v| v.as_str())
                .filter_map(|s| uuid::Uuid::parse_str(s).ok())
                .collect::<Vec<uuid::Uuid>>()
        })
        .unwrap_or_default();

    let updates = crate::services::contact::ContactUpdate {
        status: update_req.get("status").and_then(|v| v.as_str()).map(|s| s.to_string()),
        tags: update_req.get("tags").and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect()),
        custom_fields: update_req.get("custom_fields").cloned(),
    };

    match state.contact_service.bulk_update_contacts(
        &contact_ids,
        updates,
        &authenticated_user.organization.id.to_string()
    ).await {
        Ok(updated_count) => {
            let response = serde_json::json!({
                "message": format!("Successfully updated {} contacts", updated_count),
                "updated_count": updated_count
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

pub async fn update_contact_handler(
    State(state): State<AppState>,
    Path(contact_id): Path<String>,
    authenticated_user: AuthenticatedUser,
    Json(update_req): Json<serde_json::Value>,
) -> Result<Json<ApiResponse<Contact>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Build dynamic update query
    let mut query = "UPDATE contacts SET updated_at = NOW()".to_string();
    let mut params: Vec<String> = Vec::new();
    let mut param_count = 1;

    if let Some(email) = update_req.get("email").and_then(|v| v.as_str()) {
        if !email.is_empty() {
            query.push_str(&format!(", email = ${}", param_count));
            params.push(email.to_string());
            param_count += 1;
        }
    }

    if let Some(first_name) = update_req.get("first_name").and_then(|v| v.as_str()) {
        query.push_str(&format!(", first_name = ${}", param_count));
        params.push(first_name.to_string());
        param_count += 1;
    }

    if let Some(last_name) = update_req.get("last_name").and_then(|v| v.as_str()) {
        query.push_str(&format!(", last_name = ${}", param_count));
        params.push(last_name.to_string());
        param_count += 1;
    }

    if let Some(company) = update_req.get("company").and_then(|v| v.as_str()) {
        query.push_str(&format!(", company = ${}", param_count));
        params.push(company.to_string());
        param_count += 1;
    }

    if let Some(job_title) = update_req.get("job_title").and_then(|v| v.as_str()) {
        query.push_str(&format!(", job_title = ${}", param_count));
        params.push(job_title.to_string());
        param_count += 1;
    }

    if let Some(tags) = update_req.get("tags").and_then(|v| v.as_array()) {
        let tags_vec: Vec<String> = tags.iter()
            .filter_map(|v| v.as_str())
            .map(|s| s.to_string())
            .collect();
        if !tags_vec.is_empty() {
            query.push_str(&format!(", tags = ${}", param_count));
            params.push(format!("{{{}}}", tags_vec.join(",")));
            param_count += 1;
        }
    }

    if let Some(custom_fields) = update_req.get("custom_fields") {
        query.push_str(&format!(", custom_fields = ${}", param_count));
        params.push(custom_fields.to_string());
        param_count += 1;
    }

    if let Some(status) = update_req.get("status").and_then(|v| v.as_str()) {
        query.push_str(&format!(", status = ${}", param_count));
        params.push(status.to_string());
        param_count += 1;
    }

    query.push_str(&format!(" WHERE id = ${} RETURNING *", param_count));
    params.push(contact_id.clone());

    let contact: Contact = state.database
        .fetch_one_in_schema(&schema_name, &query, &params)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::success_with_message(
        contact,
        "Contact updated successfully".to_string(),
    )))
}

pub async fn delete_contact_handler(
    State(state): State<AppState>,
    Path(contact_id): Path<String>,
    authenticated_user: AuthenticatedUser,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let schema_name = state.database
        .get_schema_for_organization(&authenticated_user.organization.id.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut args = sqlx::postgres::PgArguments::default();
    args.add(contact_id.parse::<Uuid>().unwrap());

    let result = state.database
        .execute_in_schema_with_args(
            &schema_name,
            "DELETE FROM contacts WHERE id = $1",
            args,
        )
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if result.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }

    Ok(Json(ApiResponse::success_with_message(
        serde_json::json!({ "deleted": true }),
        "Contact deleted successfully".to_string(),
    )))
}
