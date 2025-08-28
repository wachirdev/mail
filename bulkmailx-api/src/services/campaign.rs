use std::collections::HashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc, Duration};
use serde::{Deserialize, Serialize};

use crate::{
    database::Database,
    models::{Campaign, CampaignStatus, Contact, ContactList, ApiResponse},
    utils::errors::AppError,
};
use sqlx::Arguments;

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

    /// Get a single campaign by ID for an organization
    pub async fn get_campaign(&self, campaign_id: Uuid, organization_id: &str) -> Result<Campaign, AppError> {
        let schema_name = self
            .database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);

        let campaign: Campaign = self
            .database
            .fetch_one_in_schema_with_args(
                &schema_name,
                "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,\n                    total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,\n                    created_by, created_at, updated_at\n                 FROM campaigns WHERE id = $1",
                args,
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to fetch campaign: {}", e)))?;

        Ok(campaign)
    }

    /// Get campaign statistics for an organization
    pub async fn get_campaign_stats(&self, organization_id: &str) -> Result<CampaignStats, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        // Get campaign counts by status
        let campaign_counts: Vec<(String, i64)> = self
            .database
            .fetch_all_in_schema_with_args(
                &schema_name,
                "SELECT status, COUNT(*) FROM campaigns GROUP BY status",
                sqlx::postgres::PgArguments::default(),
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
        let metrics: Option<(i64, i64, i64, i64, i64)> = self
            .database
            .fetch_optional_in_schema_with_args(
                &schema_name,
                "SELECT
                    COALESCE(SUM(total_recipients), 0),
                    COALESCE(SUM(sent_count), 0),
                    COALESCE(SUM(opened_count), 0),
                    COALESCE(SUM(clicked_count), 0),
                    COALESCE(SUM(bounced_count), 0)
                 FROM campaigns WHERE status = 'sent'",
                sqlx::postgres::PgArguments::default(),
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

    /// Get campaigns by status for an organization
    pub async fn get_campaigns_by_status(&self, organization_id: &str, status: &str) -> Result<Vec<Campaign>, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(status);

        let campaigns: Vec<Campaign> = self.database
            .fetch_all_in_schema_with_args(
                &schema_name,
                "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,
                        total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,
                        created_by, created_at, updated_at
                 FROM campaigns WHERE status = $1 ORDER BY created_at DESC",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to fetch campaigns: {}", e)))?;

        Ok(campaigns)
    }

    /// Schedule a campaign for sending
    pub async fn schedule_campaign(&self, campaign_id: Uuid, scheduled_at: DateTime<Utc>, organization_id: &str) -> Result<(), AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(scheduled_at);
        args.add(campaign_id);

        self.database
            .execute_in_schema_with_args(
                &schema_name,
                "UPDATE campaigns SET status = 'scheduled', scheduled_at = $1, updated_at = NOW() WHERE id = $2",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to schedule campaign: {}", e)))?;

        Ok(())
    }

    /// Pause a running campaign
    pub async fn pause_campaign(&self, campaign_id: Uuid, organization_id: &str) -> Result<(), AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);

        self.database
            .execute_in_schema_with_args(
                &schema_name,
                "UPDATE campaigns SET status = 'paused', updated_at = NOW() WHERE id = $1 AND status = 'sending'",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to pause campaign: {}", e)))?;

        Ok(())
    }

    /// Resume a paused campaign
    pub async fn resume_campaign(&self, campaign_id: Uuid, organization_id: &str) -> Result<(), AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);

        self.database
            .execute_in_schema_with_args(
                &schema_name,
                "UPDATE campaigns SET status = 'sending', updated_at = NOW() WHERE id = $1 AND status = 'paused'",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to resume campaign: {}", e)))?;

        Ok(())
    }

    /// Get campaign performance comparison
    pub async fn compare_campaigns(&self, campaign_ids: &[Uuid], organization_id: &str) -> Result<HashMap<Uuid, CampaignPerformance>, AppError> {
        let mut results = HashMap::new();

        for &campaign_id in campaign_ids {
            if let Ok(performance) = self.get_campaign_performance(campaign_id, organization_id).await {
                results.insert(campaign_id, performance);
            }
        }

        Ok(results)
    }

    /// Archive old campaigns
    pub async fn archive_old_campaigns(&self, days_old: i64, organization_id: &str) -> Result<i64, AppError> {
        let schema_name = self.database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let cutoff_date = Utc::now() - Duration::days(days_old);
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(cutoff_date);

        let result = self.database
            .execute_in_schema_with_args(
                &schema_name,
                "UPDATE campaigns SET status = 'archived', updated_at = NOW()
                 WHERE status IN ('sent', 'cancelled') AND updated_at < $1",
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to archive campaigns: {}", e)))?;

        Ok(result.rows_affected() as i64)
    }

    /// Create a new campaign
    pub async fn create_campaign(
        &self,
        campaign_req: crate::models::CreateCampaignRequest,
        user_id: Uuid,
        organization_id: &str,
    ) -> Result<Campaign, AppError> {
        let schema_name = self
            .database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;
        // Calculate total recipients from contact lists
        let total_recipients = if campaign_req.contact_list_ids.is_empty() {
            0
        } else {
            // Count contacts in the specified lists
            let placeholders: Vec<String> = (1..=campaign_req.contact_list_ids.len())
                .map(|i| format!("${}", i))
                .collect();
            let query = format!(
                "SELECT COUNT(*) FROM contacts WHERE list_id IN ({})",
                placeholders.join(",")
            );

            let mut args = sqlx::postgres::PgArguments::default();
            for list_id in &campaign_req.contact_list_ids {
                let list_id_uuid = Uuid::parse_str(list_id)
                    .map_err(|_| AppError::Validation("Invalid list ID".to_string()))?;
                args.add(list_id_uuid);
            }

            let count: (i64,) = self
                .database
                .fetch_one_in_schema_with_args(&schema_name, &query, args)
                .await
                .map_err(|e| AppError::Internal(format!("Failed to count contacts: {}", e)))?;

            count.0 as i32
        };

        let campaign_id = Uuid::new_v4();
        let status = if campaign_req.is_draft {
            CampaignStatus::Draft
        } else {
            CampaignStatus::Scheduled
        };

        let scheduled_at = campaign_req
            .scheduled_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&Utc));

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);
        args.add(&campaign_req.name);
        args.add(&campaign_req.subject);
        args.add(&campaign_req.from_name);
        args.add(&campaign_req.from_email);
        args.add(&campaign_req.html_content);
        args.add(&campaign_req.text_content);
        args.add(&campaign_req.contact_list_ids);
        args.add(&campaign_req.template_id);
        args.add(status);
        args.add(user_id);
        args.add(organization_id);
        args.add(total_recipients);

        let campaign: Campaign = self
            .database
            .fetch_one_in_schema_with_args(
                &schema_name,
                r#"
                INSERT INTO campaigns (
                    id, name, subject, from_name, from_email, html_content, text_content,
                    contact_list_ids, template_id, status, created_by, organization_id,
                    created_at, updated_at, total_recipients
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NOW(), NOW(), $13)
                RETURNING
                    id, name, subject, from_name, from_email, html_content, text_content,
                    contact_list_ids, template_id, status, created_by, organization_id,
                    created_at, updated_at, sent_at, scheduled_at, paused_at, completed_at,
                    total_recipients, sent_count, delivered_count, opened_count, clicked_count,
                    bounced_count, unsubscribed_count, complained_count
                "#,
                args
            )
            .await
            .map_err(|e| AppError::Internal(format!("Failed to create campaign: {}", e)))?;

        Ok(campaign)
    }

    /// Duplicate an existing campaign
    pub async fn duplicate_campaign(
        &self,
        campaign_id: Uuid,
        organization_id: &str,
        new_name: Option<String>,
        user_id: Uuid,
    ) -> Result<Campaign, AppError> {
        // Get the original campaign
        let original = self.get_campaign(campaign_id, organization_id).await?;

        let schema_name = self
            .database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        // Create the new campaign name
        let name = new_name.unwrap_or_else(|| format!("{} (Copy)", original.name));

        // Create a new campaign with duplicated data
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(Uuid::new_v4()); // new campaign id
        args.add(&name);
        args.add(&original.subject);
        args.add(&original.html_content);
        args.add(&original.text_content);
        args.add(&original.from_name);
        args.add(&original.from_email);
        args.add(&original.contact_list_ids);
        args.add(&original.template_id);
        args.add(CampaignStatus::Draft); // Always start as draft
        args.add(user_id);
        args.add(organization_id);

        let query = r#"
            INSERT INTO campaigns (
                id, name, subject, html_content, text_content,
                from_name, from_email, contact_list_ids, template_id,
                status, created_by, organization_id, created_at, updated_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NOW(), NOW())
            RETURNING
                id, name, subject, html_content, text_content,
                from_name, from_email, contact_list_ids, template_id,
                status, created_by, organization_id, created_at, updated_at,
                sent_at, scheduled_at, paused_at, completed_at,
                total_recipients, sent_count, opened_count, clicked_count, bounced_count,
                unsubscribed_count, complained_count
        "#;

        let campaign: Campaign = self
            .database
            .fetch_one_in_schema_with_args(&schema_name, query, args)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to duplicate campaign: {}", e)))?;

        Ok(campaign)
    }

    /// Get campaign performance metrics
    pub async fn get_campaign_performance(
        &self,
        campaign_id: Uuid,
        organization_id: &str,
    ) -> Result<CampaignPerformance, AppError> {
        let schema_name = self
            .database
            .get_schema_for_organization(organization_id)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);

        let query = r#"
            SELECT
                c.total_recipients,
                c.sent_count,
                c.opened_count,
                c.clicked_count,
                c.bounced_count,
                c.unsubscribed_count,
                c.complained_count,
                CASE WHEN c.sent_count > 0 THEN (c.opened_count::float / c.sent_count::float) * 100 ELSE 0 END as open_rate,
                CASE WHEN c.sent_count > 0 THEN (c.clicked_count::float / c.sent_count::float) * 100 ELSE 0 END as click_rate,
                CASE WHEN c.sent_count > 0 THEN (c.bounced_count::float / c.sent_count::float) * 100 ELSE 0 END as bounce_rate,
                CASE WHEN c.opened_count > 0 THEN (c.clicked_count::float / c.opened_count::float) * 100 ELSE 0 END as click_through_rate
            FROM campaigns c
            WHERE c.id = $1
        "#;

        let row: (i64, i64, i64, i64, i64, i64, i64, f64, f64, f64, f64) = self
            .database
            .fetch_one_in_schema_with_args(&schema_name, query, args)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to get campaign performance: {}", e)))?;

        Ok(CampaignPerformance {
            campaign_id,
            campaign_name: "Campaign".to_string(), // TODO: Get actual campaign name
            sent_at: None, // TODO: Get actual sent_at
            total_recipients: row.0 as i32,
            sent_count: row.1 as i32,
            delivered_count: row.1 as i32, // Approximate
            opened_count: row.2 as i32,
            clicked_count: row.3 as i32,
            bounced_count: row.4 as i32,
            open_rate: row.7,
            click_rate: row.8,
            bounce_rate: row.9,
        })
    }
}
