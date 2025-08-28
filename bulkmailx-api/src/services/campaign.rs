use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    database::Database,
    models::{Campaign, CampaignStatus, Contact, ContactList, ApiResponse},
    utils::errors::AppError,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignStats {
    pub total_campaigns: i64,
    pub draft_campaigns: i64,
    pub scheduled_campaigns: i64,
    pub sent_campaigns: i64,
    pub total_recipients: i64,
    pub total_sent: i64,
    pub total_opened: i64,
    pub total_clicked: i64,
    pub total_bounced: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignPerformance {
    pub campaign_id: Uuid,
    pub campaign_name: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub total_recipients: i32,
    pub sent_count: i32,
    pub delivered_count: i32,
    pub opened_count: i32,
    pub clicked_count: i32,
    pub bounced_count: i32,
    pub open_rate: f64,
    pub click_rate: f64,
    pub bounce_rate: f64,
}

pub struct CampaignService {
    database: Database,
}

impl CampaignService {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Get campaign statistics for an organization
    pub async fn get_campaign_stats(&self, organization_id: &str) -> Result<CampaignStats, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        // Get campaign counts by status
        let campaign_counts: Vec<(String, i64)> = self.database
            .fetch_all_in_schema(
                &schema_name,
                "SELECT status, COUNT(*) FROM campaigns GROUP BY status",
                &[]
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to fetch campaign counts: {}", e)))?;

        let mut stats = CampaignStats {
            total_campaigns: 0,
            draft_campaigns: 0,
            scheduled_campaigns: 0,
            sent_campaigns: 0,
            total_recipients: 0,
            total_sent: 0,
            total_opened: 0,
            total_clicked: 0,
            total_bounced: 0,
        };

        for (status, count) in campaign_counts {
            stats.total_campaigns += count;
            match status.as_str() {
                "draft" => stats.draft_campaigns = count,
                "scheduled" => stats.scheduled_campaigns = count,
                "sent" => stats.sent_campaigns = count,
                _ => {}
            }
        }

        // Get aggregate metrics
        let metrics: Option<(i64, i64, i64, i64, i64)> = self.database
            .fetch_optional_in_schema(
                &schema_name,
                "SELECT
                    COALESCE(SUM(total_recipients), 0),
                    COALESCE(SUM(sent_count), 0),
                    COALESCE(SUM(opened_count), 0),
                    COALESCE(SUM(clicked_count), 0),
                    COALESCE(SUM(bounced_count), 0)
                 FROM campaigns WHERE status = 'sent'",
                &[]
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to fetch metrics: {}", e)))?;

        if let Some((recipients, sent, opened, clicked, bounced)) = metrics {
            stats.total_recipients = recipients;
            stats.total_sent = sent;
            stats.total_opened = opened;
            stats.total_clicked = clicked;
            stats.total_bounced = bounced;
        }

        Ok(stats)
    }
}
