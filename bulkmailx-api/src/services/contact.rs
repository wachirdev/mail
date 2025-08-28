use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};
use csv::Reader;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct ImportOptions {
    pub skip_duplicates: bool,
    pub update_existing: bool,
}



use crate::{
    database::Database,
    models::{Contact, ContactList, ApiResponse, ContactStatus},
    utils::errors::AppError,
};
use sqlx::Arguments;

#[derive(Debug, Clone)]
pub struct SegmentationCriteria {
    pub status: Option<String>,
    pub tags: Vec<String>,
    pub custom_fields: std::collections::HashMap<String, String>,
    pub subscribed_after: Option<DateTime<Utc>>,
    pub subscribed_before: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct BulkUpdateData {
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
    pub custom_fields: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactStats {
    pub total_contacts: i64,
    pub active_contacts: i64,
    pub unsubscribed_contacts: i64,
    pub bounced_contacts: i64,
    pub total_lists: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactImportResult {
    pub total_processed: usize,
    pub successfully_imported: usize,
    pub duplicates_skipped: usize,
    pub errors: Vec<String>,
    pub invalid_emails: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactImportOptions {
    pub skip_duplicates: bool,
    pub update_existing: bool,
    pub list_id: Option<Uuid>,
    pub tags: Option<Vec<String>>,
    pub custom_fields: Option<HashMap<String, String>>,
}

pub struct ContactService {
    database: Database,
}

impl ContactService {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Import contacts from CSV data
    pub async fn import_contacts_csv(
        &self,
        csv_data: &[u8],
        options: ContactImportOptions,
        organization_id: &str,
        user_id: Uuid,
    ) -> Result<ContactImportResult, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut reader = Reader::from_reader(csv_data);
        let mut result = ContactImportResult {
            total_processed: 0,
            successfully_imported: 0,
            duplicates_skipped: 0,
            errors: Vec::new(),
            invalid_emails: Vec::new(),
        };

        // Get headers to map CSV columns
        let headers = reader.headers()
            .map_err(|e| AppError::BadRequest(format!("Invalid CSV format: {}", e)))?
            .clone();

        let mut records = reader.into_records();
        while let Some(record) = records.next() {
            result.total_processed += 1;

            let record = match record {
                Ok(r) => r,
                Err(e) => {
                    result.errors.push(format!("Row {}: {}", result.total_processed, e));
                    continue;
                }
            };

            match self.process_contact_record(&record, &headers, &options, &schema_name, user_id).await {
                Ok(true) => result.successfully_imported += 1,
                Ok(false) => result.duplicates_skipped += 1,
                Err(e) => {
                    if e.to_string().contains("email") {
                        result.invalid_emails.push(record.get(0).unwrap_or("unknown").to_string());
                    } else {
                        result.errors.push(format!("Row {}: {}", result.total_processed, e));
                    }
                }
            }
        }

        Ok(result)
    }

    /// Process a single contact record from CSV
    async fn process_contact_record(
        &self,
        record: &csv::StringRecord,
        headers: &csv::StringRecord,
        options: &ContactImportOptions,
        schema_name: &str,
        user_id: Uuid,
    ) -> Result<bool, AppError> {
        // Extract basic contact data
        let email = self.extract_field(record, headers, "email")?;
        let first_name = self.extract_field(record, headers, "first_name").ok();
        let last_name = self.extract_field(record, headers, "last_name").ok();
        let company = self.extract_field(record, headers, "company").ok();
        let job_title = self.extract_field(record, headers, "job_title").ok();

        // Validate email
        if !self.is_valid_email(&email) {
            return Err(AppError::BadRequest("Invalid email address".to_string()));
        }

        // Check for duplicates if needed
        if options.skip_duplicates {
            let mut check_args = sqlx::postgres::PgArguments::default();
            check_args.add(&email);

            let existing: Option<(Uuid,)> = self.database
                .fetch_optional_in_schema_with_args(
                    schema_name,
                    "SELECT id FROM contacts WHERE email = $1",
                    check_args
                )
                .await
                .map_err(|e| AppError::Internal(format!("Failed to check for duplicates: {}", e)))?;

            if existing.is_some() {
                return Ok(false); // Duplicate found, skipped
            }
        }

        // Extract custom fields
        let mut custom_fields = options.custom_fields.clone().unwrap_or_default();
        for (i, header) in headers.iter().enumerate() {
            let header_lower = header.to_lowercase();
            if !["email", "first_name", "last_name", "company", "job_title"].contains(&header_lower.as_str()) {
                if let Some(value) = record.get(i) {
                    if !value.trim().is_empty() {
                        custom_fields.insert(header.to_string(), value.to_string());
                    }
                }
            }
        }

        // Create contact
        let contact_id = Uuid::new_v4();
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(contact_id);
        args.add(&email);
        args.add(&first_name);
        args.add(&last_name);
        args.add(&company);
        args.add(&job_title);
        let custom_fields_json = serde_json::to_value(&custom_fields).unwrap_or(serde_json::Value::Null);
        args.add(custom_fields_json);
        args.add(&options.tags);
        args.add(options.list_id);
        args.add(user_id);

        self.database
            .execute_in_schema_with_args(
                schema_name,
                "INSERT INTO contacts (id, email, first_name, last_name, company, job_title, custom_fields, tags, list_id, created_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to create contact: {}", e)))?;

        Ok(true)
    }

    /// Extract field from CSV record
    fn extract_field(&self, record: &csv::StringRecord, headers: &csv::StringRecord, field_name: &str) -> Result<String, AppError> {
        for (i, header) in headers.iter().enumerate() {
            if header.to_lowercase() == field_name {
                return record.get(i)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::BadRequest(format!("Missing required field: {}", field_name)));
            }
        }
        Err(AppError::BadRequest(format!("Required field not found: {}", field_name)))
    }

    /// Validate email address
    fn is_valid_email(&self, email: &str) -> bool {
        // Simple email validation - in production, use a proper email validation library
        email.contains('@') && email.contains('.') && email.len() > 5
    }

    /// Get contact statistics for an organization
    pub async fn get_contact_stats(&self, organization_id: &str) -> Result<ContactStats, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        // Get contact counts by status
        let contact_counts: Vec<(String, i64)> = self
            .database
            .fetch_all_in_schema_with_args(
                &schema_name,
                "SELECT status, COUNT(*) FROM contacts GROUP BY status",
                sqlx::postgres::PgArguments::default(),
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to fetch contact counts: {}", e)))?;

        let mut stats = ContactStats {
            total_contacts: 0,
            active_contacts: 0,
            unsubscribed_contacts: 0,
            bounced_contacts: 0,
            total_lists: 0,
        };

        for (status, count) in contact_counts {
            stats.total_contacts += count;
            match status.as_str() {
                "active" => stats.active_contacts = count,
                "unsubscribed" => stats.unsubscribed_contacts = count,
                "bounced" => stats.bounced_contacts = count,
                _ => {}
            }
        }

        // Get total lists
        let list_count: Option<(i64,)> = self
            .database
            .fetch_optional_in_schema_with_args(
                &schema_name,
                "SELECT COUNT(*) FROM contact_lists",
                sqlx::postgres::PgArguments::default(),
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to fetch list count: {}", e)))?;

        if let Some((count,)) = list_count {
            stats.total_lists = count;
        }

        Ok(stats)
    }

    /// Segment contacts based on criteria
    pub async fn segment_contacts(
        &self,
        organization_id: &str,
        criteria: ContactSegmentationCriteria,
    ) -> Result<Vec<Contact>, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let (where_clause, args) = self.build_segmentation_query(criteria);

        let query = format!(
            "SELECT id, email, first_name, last_name, company, job_title, custom_fields, tags, status,
                    list_id, subscribed_at, unsubscribed_at, created_at, updated_at
             FROM contacts WHERE {} ORDER BY created_at DESC",
            where_clause
        );

        let contacts: Vec<Contact> = self.database
            .fetch_all_in_schema(&schema_name, &query, &args)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to segment contacts: {}", e)))?;

        Ok(contacts)
    }

    /// Build segmentation query
    fn build_segmentation_query(&self, criteria: ContactSegmentationCriteria) -> (String, Vec<String>) {
        let mut conditions = Vec::new();
        let mut params = Vec::new();

        // Status filter
        if let Some(status) = criteria.status {
            conditions.push(format!("status = ${}", params.len() + 1));
            params.push(status);
        }

        // List filter
        if let Some(list_id) = criteria.list_id {
            conditions.push(format!("list_id = ${}", params.len() + 1));
            params.push(list_id.to_string());
        }

        // Tag filter
        if let Some(tag) = criteria.tag {
            conditions.push(format!("${} = ANY(tags)", params.len() + 1));
            params.push(tag);
        }

        // Custom field filter
        if let Some((field, value)) = criteria.custom_field {
            conditions.push(format!("custom_fields->>${} = ${}", field, params.len() + 1));
            params.push(value);
        }

        // Date range filter
        if let Some(subscribed_after) = criteria.subscribed_after {
            conditions.push(format!("subscribed_at >= ${}", params.len() + 1));
            params.push(subscribed_after.to_rfc3339());
        }

        if let Some(subscribed_before) = criteria.subscribed_before {
            conditions.push(format!("subscribed_at <= ${}", params.len() + 1));
            params.push(subscribed_before.to_rfc3339());
        }

        let where_clause = if conditions.is_empty() {
            "1=1".to_string()
        } else {
            conditions.join(" AND ")
        };

        (where_clause, params)
    }

    /// Bulk update contacts
    pub async fn bulk_update_contacts(
        &self,
        contact_ids: &[Uuid],
        updates: ContactUpdate,
        organization_id: &str,
    ) -> Result<usize, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut update_fields = Vec::new();
        let mut args = sqlx::postgres::PgArguments::default();
        let mut param_count = 1;

        // Build update query dynamically
        if let Some(status) = updates.status {
            update_fields.push(format!("status = ${}", param_count));
            args.add(status);
            param_count += 1;
        }

        if let Some(tags) = updates.tags {
            update_fields.push(format!("tags = ${}", param_count));
            args.add(tags);
            param_count += 1;
        }

        if let Some(custom_fields) = updates.custom_fields {
            update_fields.push(format!("custom_fields = ${}", param_count));
            args.add(custom_fields);
            param_count += 1;
        }

        if update_fields.is_empty() {
            return Ok(0);
        }

        update_fields.push("updated_at = NOW()".to_string());

        // Add contact IDs for IN clause
        let placeholders: Vec<String> = contact_ids.iter()
            .enumerate()
            .map(|(i, _)| format!("${}", param_count + i))
            .collect();

        for contact_id in contact_ids {
            args.add(contact_id);
        }

        let query = format!(
            "UPDATE contacts SET {} WHERE id IN ({})",
            update_fields.join(", "),
            placeholders.join(", ")
        );

        let result = self.database
            .execute_in_schema_with_args(&schema_name, &query, args)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to bulk update contacts: {}", e)))?;

        Ok(result.rows_affected() as usize)
    }

    /// Export contacts to CSV
    pub async fn export_contacts_csv(
        &self,
        organization_id: &str,
        list_id: Option<Uuid>,
        status: Option<String>,
    ) -> Result<String, AppError> {
        let contacts = self.segment_contacts(
            organization_id,
            ContactSegmentationCriteria {
                list_id,
                status,
                ..Default::default()
            }
        ).await?;

        if contacts.is_empty() {
            return Ok("email,first_name,last_name,company,job_title,status,subscribed_at\n".to_string());
        }

        let mut csv = String::new();

        // Add headers
        csv.push_str("email,first_name,last_name,company,job_title,status,subscribed_at\n");

        // Add data rows
        for contact in contacts {
            let row = format!(
                "{},{},{},{},{},{},{}\n",
                contact.email,
                contact.first_name.unwrap_or_default(),
                contact.last_name.unwrap_or_default(),
                contact.company.unwrap_or_default(),
                contact.job_title.unwrap_or_default(),
                serde_json::to_string(&contact.status).unwrap_or_else(|_| "\"active\"".to_string()),
                contact.subscribed_at.to_rfc3339()
            );
            csv.push_str(&row);
        }

        Ok(csv)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ContactSegmentationCriteria {
    pub status: Option<String>,
    pub list_id: Option<Uuid>,
    pub tag: Option<String>,
    pub custom_field: Option<(String, String)>,
    pub subscribed_after: Option<DateTime<Utc>>,
    pub subscribed_before: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct ContactUpdate {
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
    pub custom_fields: Option<serde_json::Value>,
}
