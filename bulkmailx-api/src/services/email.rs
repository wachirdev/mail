use handlebars::Handlebars;
use serde_json::Value;
use std::collections::HashMap;
use uuid::Uuid;
use sqlx::Arguments;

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

        // TODO: Implement actual SMTP sending with the SMTP service
        // For now, we'll log the email preparation and record the send in database
        tracing::info!("Email prepared for {}: {}", contact.email, campaign.subject);

        // Record email send in database
        let message_id = Uuid::new_v4().to_string();
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign.id);
        args.add(contact.id);
        args.add(&contact.email);
        args.add("sent");
        args.add(&message_id);

        database.execute_in_schema_with_args(
            schema_name,
            "INSERT INTO campaign_sends (campaign_id, contact_id, email, status, message_id)
             VALUES ($1, $2, $3, $4, $5)",
            args
        ).await?;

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
        // Update contact status to unsubscribed
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(contact_id);

        database.execute_in_schema_with_args(
            schema_name,
            "UPDATE contacts SET status = 'unsubscribed', unsubscribed_at = NOW() WHERE id = $1",
            args
        ).await?;

        // Record unsubscribe event
        let mut event_args = sqlx::postgres::PgArguments::default();
        event_args.add(campaign_id);
        event_args.add(contact_id);
        event_args.add("unsubscribed");

        database.execute_in_schema_with_args(
            schema_name,
            "INSERT INTO analytics_events (campaign_id, contact_id, event_type) VALUES ($1, $2, $3)",
            event_args
        ).await?;

        tracing::info!("Contact {} unsubscribed from campaign {} in schema {}", contact_id, campaign_id, schema_name);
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
        // Record tracking event in database
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);
        args.add(contact_id);
        args.add(event_type);
        args.add(&metadata);

        database.execute_in_schema_with_args(
            schema_name,
            "INSERT INTO analytics_events (campaign_id, contact_id, event_type, metadata)
             VALUES ($1, $2, $3, $4)",
            args
        ).await?;

        // Update campaign metrics based on event type
        match event_type {
            "opened" => {
                let mut metric_args = sqlx::postgres::PgArguments::default();
                metric_args.add(campaign_id);
                database.execute_in_schema_with_args(
                    schema_name,
                    "UPDATE campaigns SET opened_count = opened_count + 1 WHERE id = $1",
                    metric_args
                ).await?;
            },
            "clicked" => {
                let mut metric_args = sqlx::postgres::PgArguments::default();
                metric_args.add(campaign_id);
                database.execute_in_schema_with_args(
                    schema_name,
                    "UPDATE campaigns SET clicked_count = clicked_count + 1 WHERE id = $1",
                    metric_args
                ).await?;
            },
            "bounced" => {
                let mut metric_args = sqlx::postgres::PgArguments::default();
                metric_args.add(campaign_id);
                database.execute_in_schema_with_args(
                    schema_name,
                    "UPDATE campaigns SET bounced_count = bounced_count + 1 WHERE id = $1",
                    metric_args
                ).await?;
            },
            "complained" => {
                let mut metric_args = sqlx::postgres::PgArguments::default();
                metric_args.add(campaign_id);
                database.execute_in_schema_with_args(
                    schema_name,
                    "UPDATE campaigns SET complained_count = complained_count + 1 WHERE id = $1",
                    metric_args
                ).await?;
            },
            _ => {} // Ignore unknown event types
        }

        tracing::info!("Email event tracked: campaign={}, contact={}, type={}, schema={}",
                      campaign_id, contact_id, event_type, schema_name);
        Ok(())
    }
}
