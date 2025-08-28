use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc, Duration};
use serde::{Deserialize, Serialize};

use crate::{
    database::Database,
    utils::errors::AppError,
};
use sqlx::Arguments;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsEvent {
    pub id: Uuid,
    pub campaign_id: Uuid,
    pub contact_id: Uuid,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub metadata: Option<serde_json::Value>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignAnalytics {
    pub campaign_id: Uuid,
    pub campaign_name: String,
    pub total_recipients: i32,
    pub sent_count: i32,
    pub delivered_count: i32,
    pub opened_count: i32,
    pub unique_opened_count: i32,
    pub clicked_count: i32,
    pub unique_clicked_count: i32,
    pub bounced_count: i32,
    pub complained_count: i32,
    pub unsubscribed_count: i32,
    pub open_rate: f64,
    pub click_rate: f64,
    pub bounce_rate: f64,
    pub unsubscribe_rate: f64,
}

pub struct AnalyticsService {
    database: Database,
}

impl AnalyticsService {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Track email event (open, click, bounce, etc.)
    pub async fn track_event(
        &self,
        campaign_id: Uuid,
        contact_id: Uuid,
        event_type: &str,
        organization_id: &str,
        metadata: Option<serde_json::Value>,
        ip_address: Option<&str>,
        user_agent: Option<&str>,
    ) -> Result<(), AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let event_id = Uuid::new_v4();
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(event_id);
        args.add(campaign_id);
        args.add(contact_id);
        args.add(event_type);
        args.add(&metadata);
        args.add(ip_address);
        args.add(user_agent);

        self.database
            .execute_in_schema_with_args(
                &schema_name,
                "INSERT INTO analytics_events (id, campaign_id, contact_id, event_type, metadata, ip_address, user_agent)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to track event: {}", e)))?;

        // Update campaign metrics based on event type
        self.update_campaign_metrics(campaign_id, event_type, organization_id).await?;

        Ok(())
    }

    /// Update aggregate counters on campaign for the given event type
    pub async fn update_campaign_metrics(
        &self,
        campaign_id: Uuid,
        event_type: &str,
        organization_id: &str,
    ) -> Result<(), AppError> {
        let schema_name = self
            .database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let (query, mut args) = match event_type {
            "opened" => {
                let mut args = sqlx::postgres::PgArguments::default();
                args.add(campaign_id);
                (
                    "UPDATE campaigns SET opened_count = opened_count + 1, updated_at = NOW() WHERE id = $1",
                    args,
                )
            }
            "clicked" => {
                let mut args = sqlx::postgres::PgArguments::default();
                args.add(campaign_id);
                (
                    "UPDATE campaigns SET clicked_count = clicked_count + 1, updated_at = NOW() WHERE id = $1",
                    args,
                )
            }
            "bounced" => {
                let mut args = sqlx::postgres::PgArguments::default();
                args.add(campaign_id);
                (
                    "UPDATE campaigns SET bounced_count = bounced_count + 1, updated_at = NOW() WHERE id = $1",
                    args,
                )
            }
            "complained" => {
                let mut args = sqlx::postgres::PgArguments::default();
                args.add(campaign_id);
                (
                    "UPDATE campaigns SET complained_count = complained_count + 1, updated_at = NOW() WHERE id = $1",
                    args,
                )
            }
            "unsubscribed" => {
                let mut args = sqlx::postgres::PgArguments::default();
                args.add(campaign_id);
                (
                    "UPDATE campaigns SET unsubscribed_count = unsubscribed_count + 1, updated_at = NOW() WHERE id = $1",
                    args,
                )
            }
            _ => {
                // Unknown event type; no-op
                let mut args = sqlx::postgres::PgArguments::default();
                args.add(campaign_id);
                (
                    "UPDATE campaigns SET updated_at = NOW() WHERE id = $1",
                    args,
                )
            }
        };

        self
            .database
            .execute_in_schema_with_args(&schema_name, query, args)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to update campaign metrics: {}", e)))?;

        Ok(())
    }
}
