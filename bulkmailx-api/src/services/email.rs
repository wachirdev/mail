use handlebars::Handlebars;
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;

use crate::{
    database::Database,
    models::{Campaign, Contact, Organization},
    routes::AppState,
};

pub struct EmailService {
    template_engine: Handlebars<'static>,
}

impl EmailService {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut template_engine = Handlebars::new();
        template_engine.register_escape_fn(handlebars::no_escape);

        Ok(Self {
            template_engine,
        })
    }

    pub async fn send_campaign_email(
        &self,
        campaign: &Campaign,
        contact: &Contact,
        organization: &Organization,
        database: &Database,
        schema_name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Prepare merge tags
        let mut merge_data = serde_json::json!({
            "first_name": contact.first_name,
            "last_name": contact.last_name,
            "email": contact.email,
            "company": contact.company,
            "job_title": contact.job_title,
            "organization_name": organization.name,
            "organization_domain": organization.domain,
            "primary_color": organization.primary_color,
            "secondary_color": organization.secondary_color,
        });

        // Add custom fields if they exist
        if let Some(custom_fields) = &contact.custom_fields {
            if let Value::Object(map) = custom_fields {
                for (key, value) in map {
                    merge_data[key] = value.clone();
                }
            }
        }

        // Process HTML content with merge tags
        let processed_html = self.template_engine.render_template(&campaign.html_content, &merge_data)?;

        // Generate tracking pixel
        let tracking_pixel = format!(
            "<img src=\"https://api.{}/analytics/open/{}/{}\" width=\"1\" height=\"1\" style=\"display:none;\" />",
            organization.domain, campaign.id, contact.id
        );

        // Add tracking pixel to HTML
        let tracked_html = format!("{}\n{}", processed_html, tracking_pixel);

        // Create unsubscribe URL
        let unsubscribe_token = self.generate_unsubscribe_token(contact.id, campaign.id);
        let unsubscribe_url = format!(
            "https://api.{}/unsubscribe/{}/{}",
            organization.domain, contact.id, unsubscribe_token
        );

        // Add unsubscribe link to footer
        let unsubscribe_link = format!("<a href=\"{}\">Unsubscribe</a>", unsubscribe_url);
        let final_html = tracked_html.replace("{{unsubscribe_link}}", &unsubscribe_link);

        // TODO: Implement actual SMTP sending
        // For now, we'll just log the email and mark it as sent
        tracing::info!("Sending email to {}: {}", contact.email, campaign.subject);

        // Record the send in database
        database
            .execute_in_schema(
                schema_name,
                r#"
                INSERT INTO campaign_sends (
                    campaign_id, contact_id, contact_email, status, sent_at
                ) VALUES ($1, $2, $3, $4, NOW())
                "#,
                (
                    &campaign.id,
                    &contact.id,
                    &contact.email,
                    "sent",
                ),
            )
            .await?;

        Ok(())
    }

    pub fn generate_unsubscribe_token(&self, contact_id: Uuid, campaign_id: Uuid) -> String {
        crate::utils::security::generate_unsubscribe_token(contact_id, campaign_id)
    }

    pub fn validate_unsubscribe_token(&self, token: &str, contact_id: Uuid, campaign_id: Uuid) -> bool {
        crate::utils::security::validate_unsubscribe_token(token, contact_id, campaign_id)
    }

    pub async fn unsubscribe_contact(
        &self,
        contact_id: Uuid,
        campaign_id: Uuid,
        database: &Database,
        schema_name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Mark contact as unsubscribed
        database
            .execute_in_schema(
                schema_name,
                "UPDATE contacts SET status = 'unsubscribed', unsubscribed_at = NOW() WHERE id = $1",
                (contact_id,),
            )
            .await?;

        // Log unsubscribe event
        database
            .execute_in_schema(
                schema_name,
                r#"
                INSERT INTO analytics_events (
                    campaign_id, contact_id, event_type, occurred_at
                ) VALUES ($1, $2, $3, NOW())
                "#,
                (campaign_id, contact_id, "unsubscribed"),
            )
            .await?;

        Ok(())
    }

    pub async fn track_email_event(
        &self,
        campaign_id: Uuid,
        contact_id: Uuid,
        event_type: &str,
        metadata: Option<Value>,
        database: &Database,
        schema_name: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut query = r#"
            INSERT INTO analytics_events (
                campaign_id, contact_id, event_type, occurred_at
        "#.to_string();

        let mut params: Vec<String> = Vec::new();
        let mut param_count = 3;

        if let Some(meta) = &metadata {
            query.push_str(", metadata");
            params.push(meta.to_string());
            param_count += 1;
        }

        query.push_str(") VALUES ($1, $2, $3");
        params.insert(0, campaign_id.to_string());
        params.insert(1, contact_id.to_string());
        params.insert(2, event_type.to_string());

        if metadata.is_some() {
            query.push_str(&format!(", ${}", param_count));
        }

        query.push_str(", NOW())");

        database
            .execute_in_schema(schema_name, &query, &params)
            .await?;

        // Update campaign send status
        if event_type == "opened" || event_type == "clicked" || event_type == "bounced" {
            let status = match event_type {
                "opened" => "opened",
                "clicked" => "clicked",
                "bounced" => "bounced",
                _ => "sent",
            };

            database
                .execute_in_schema(
                    schema_name,
                    r#"
                    UPDATE campaign_sends
                    SET status = $1, updated_at = NOW()
                    WHERE campaign_id = $2 AND contact_id = $3
                    "#,
                    (status, campaign_id, contact_id),
                )
                .await?;
        }

        Ok(())
    }
}
