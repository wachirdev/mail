use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    database::Database,
    models::{Template, ApiResponse},
    utils::errors::AppError,
};
use sqlx::Arguments;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateStats {
    pub total_templates: i64,
    pub default_templates: i64,
    pub custom_templates: i64,
    pub locked_templates: i64,
    pub category_counts: HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateUsage {
    pub template_id: Uuid,
    pub template_name: String,
    pub category: String,
    pub usage_count: i64,
    pub last_used: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTemplateData {
    pub name: String,
    pub html_content: String,
    pub text_content: Option<String>,
    pub category: String,
    pub is_default: Option<bool>,
    pub is_locked: Option<bool>,
}

pub struct TemplateService {
    database: Database,
}

impl TemplateService {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Create a new template
    pub async fn create_template(
        &self,
        template_data: CreateTemplateData,
        organization_id: &str,
        user_id: Uuid,
    ) -> Result<Template, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        // Validate template data
        self.validate_template_data(&template_data)?;

        let template_id = Uuid::new_v4();
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(template_id);
        args.add(&template_data.name);
        args.add(&template_data.html_content);
        args.add(&template_data.text_content);
        args.add(&template_data.category);
        args.add(template_data.is_default.unwrap_or(false));
        args.add(template_data.is_locked.unwrap_or(false));
        args.add(user_id);

        self.database
            .execute_in_schema_with_args(
                &schema_name,
                "INSERT INTO templates (id, name, html_content, text_content, category, is_default, is_locked, created_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to create template: {}", e)))?;

        let template = Template {
            id: template_id,
            name: template_data.name,
            html_content: template_data.html_content,
            text_content: template_data.text_content,
            category: template_data.category,
            is_default: template_data.is_default.unwrap_or(false),
            is_locked: template_data.is_locked.unwrap_or(false),
            created_by: user_id,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        Ok(template)
    }

    /// Validate template data
    fn validate_template_data(&self, template_data: &CreateTemplateData) -> Result<(), AppError> {
        if template_data.name.trim().is_empty() {
            return Err(AppError::BadRequest("Template name cannot be empty".to_string()));
        }

        if template_data.name.len() > 255 {
            return Err(AppError::BadRequest("Template name cannot exceed 255 characters".to_string()));
        }

        if template_data.html_content.trim().is_empty() {
            return Err(AppError::BadRequest("Template HTML content cannot be empty".to_string()));
        }

        if template_data.category.trim().is_empty() {
            return Err(AppError::BadRequest("Template category cannot be empty".to_string()));
        }

        // Basic HTML validation (check for basic structure)
        if !template_data.html_content.contains('<') || !template_data.html_content.contains('>') {
            return Err(AppError::BadRequest("Invalid HTML content".to_string()));
        }

        Ok(())
    }
}
