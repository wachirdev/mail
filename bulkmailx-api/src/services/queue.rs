use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{error, info, warn};
use uuid::Uuid;
use sqlx::Arguments;

use crate::{
    database::Database,
    services::smtp::SmtpService,
    utils::errors::AppError,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailJob {
    pub campaign_id: Uuid,
    pub contact_id: Uuid,
    pub organization_id: Uuid,
    pub email: String,
    pub subject: String,
    pub html_content: String,
    pub text_content: Option<String>,
    pub from_name: String,
    pub from_email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub company: Option<String>,
    pub job_title: Option<String>,
    pub retry_count: u32,
    pub max_retries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignJob {
    pub campaign_id: Uuid,
    pub organization_id: Uuid,
    pub contact_ids: Vec<Uuid>,
}

pub struct QueueService {
    smtp_service: Arc<SmtpService>,
    database: Database,
}

impl QueueService {
    pub fn new(
        _jetstream: Option<()>,
        smtp_service: Arc<SmtpService>,
        database: Database,
    ) -> Self {
        Self { smtp_service, database }
    }

    pub async fn enqueue_campaign(&self, job: CampaignJob) -> Result<(), AppError> {
        // No NATS available; process synchronously
        self.process_campaign_synchronously(job).await?;

        Ok(())
    }

    pub async fn enqueue_email(&self, job: EmailJob) -> Result<(), AppError> {
        // No NATS available; process synchronously
        self.process_email_synchronously(job).await?;

        Ok(())
    }

    pub async fn start_workers(&self) -> Result<(), AppError> {
        // Queue workers disabled; nothing to start
        info!("Queue workers not started (NATS disabled)");

        Ok(())
    }
    async fn process_campaign_job(
        smtp_service: &Arc<SmtpService>,
        database: &Database,
        job: CampaignJob,
    ) -> Result<(), AppError> {
        let organization_id_str = job.organization_id.to_string();

        info!("Processing campaign {} with {} contacts", job.campaign_id, job.contact_ids.len());

        // Get campaign details
        let campaign = Self::get_campaign_details(database, job.campaign_id, &organization_id_str).await?;

        // Queue individual email jobs
        for contact_id in job.contact_ids {
            let contact = Self::get_contact_details(database, contact_id, &organization_id_str).await?;

            let email_job = EmailJob {
                campaign_id: job.campaign_id,
                contact_id,
                organization_id: job.organization_id,
                email: contact.email,
                subject: campaign.subject.clone(),
                html_content: campaign.html_content.clone(),
                text_content: campaign.text_content.clone(),
                from_name: campaign.from_name.clone(),
                from_email: campaign.from_email.clone(),
                first_name: contact.first_name,
                last_name: contact.last_name,
                company: contact.company,
                job_title: contact.job_title,
                retry_count: 0,
                max_retries: 3,
            };

            // Directly process the email job synchronously
            Self::process_email_job(smtp_service, database, email_job).await?;
        }

        // Update campaign status
        Self::update_campaign_status(database, job.campaign_id, &organization_id_str, "sending").await?;

        Ok(())
    }

    async fn process_email_job(
        smtp_service: &Arc<SmtpService>,
        database: &Database,
        mut job: EmailJob,
    ) -> Result<(), AppError> {
        let organization_id_str = job.organization_id.to_string();

        // Personalize content
        let personalized_html = Self::personalize_content(&job.html_content, &job);
        let personalized_subject = Self::personalize_content(&job.subject, &job);

        // Send email
        match smtp_service.send_email(
            &job.email,
            None, // Contact name will be resolved from contact data
            &personalized_subject,
            &personalized_html,
            job.text_content.as_deref(),
            Some({
            let mut headers = std::collections::HashMap::new();
            headers.insert("X-Campaign-ID".to_string(), job.campaign_id.to_string());
            headers.insert("X-Contact-ID".to_string(), job.contact_id.to_string());
            headers.insert("List-Unsubscribe".to_string(),
                format!("<mailto:unsubscribe@{}?subject=unsubscribe-{}>",
                    "bulkmailx.local", job.contact_id));
            headers
        })
        ).await {
            Ok(message_id) => {
                info!("Email sent successfully to {} (ID: {})", job.email, message_id);

                // Record successful send
                Self::record_email_sent(database, job.campaign_id, job.contact_id, &organization_id_str, message_id).await?;

                Ok(())
            }
            Err(e) => {
                error!("Failed to send email to {}: {}", job.email, e);

                job.retry_count += 1;
                if job.retry_count < job.max_retries {
                    warn!("Retrying email to {} (attempt {})", job.email, job.retry_count);
                    // Record failure and could implement retry logic here
                    // For now, just log the failure
                } else {
                    // Record failed send
                    Self::record_email_failed(database, job.campaign_id, job.contact_id, &organization_id_str, &e.to_string()).await?;
                }

                Err(AppError::Internal(format!("Failed to send email: {}", e)))
            }
        }
    }

    async fn process_campaign_synchronously(&self, job: CampaignJob) -> Result<(), AppError> {
        let organization_id_str = job.organization_id.to_string();

        info!("Processing campaign {} synchronously", job.campaign_id);

        // Get campaign and contacts
        let campaign = Self::get_campaign_details(&self.database, job.campaign_id, &organization_id_str).await?;
        let contacts = Self::get_campaign_contacts(&self.database, job.campaign_id, &organization_id_str).await?;

        // Send emails synchronously
        for contact in contacts {
            let email_job = EmailJob {
                campaign_id: job.campaign_id,
                contact_id: contact.id,
                organization_id: contact.organization_id,
                email: contact.email.clone(),
                subject: campaign.subject.clone(),
                html_content: campaign.html_content.clone(),
                text_content: campaign.text_content.clone(),
                from_name: campaign.from_name.clone(),
                from_email: campaign.from_email.clone(),
                first_name: contact.first_name.clone(),
                last_name: contact.last_name.clone(),
                company: contact.company.clone(),
                job_title: contact.job_title.clone(),
                retry_count: 0,
                max_retries: 3,
            };

            if let Err(e) = Self::process_email_job(&self.smtp_service, &self.database, email_job).await {
                error!("Failed to send email to {}: {}", contact.email, e);
            }
        }

        Ok(())
    }

    async fn process_email_synchronously(&self, job: EmailJob) -> Result<(), AppError> {
        Self::process_email_job(&self.smtp_service, &self.database, job).await
    }

    // Helper functions
    async fn get_campaign_details(database: &Database, campaign_id: Uuid, organization_id: &str) -> Result<crate::models::Campaign, AppError> {
        let schema_name = database.get_schema_for_organization(organization_id).await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);

        let campaign = database.fetch_one_in_schema_with_args::<crate::models::Campaign>(
            &schema_name,
            "SELECT id, name, subject, from_name, from_email, html_content, text_content, status, scheduled_at, sent_at,
                    total_recipients, sent_count, delivered_count, opened_count, clicked_count, bounced_count, complained_count,
                    created_by, created_at, updated_at
             FROM campaigns WHERE id = $1",
            args
        ).await
        .map_err(|e| AppError::Internal(format!("Failed to fetch campaign: {}", e)))?;

        Ok(campaign)
    }

    async fn get_contact_details(database: &Database, contact_id: Uuid, organization_id: &str) -> Result<crate::models::Contact, AppError> {
        let schema_name = database.get_schema_for_organization(organization_id).await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(contact_id);

        let contact = database.fetch_one_in_schema_with_args::<crate::models::Contact>(
            &schema_name,
            "SELECT id, email, first_name, last_name, company, job_title, tags, custom_fields, status,
                    organization_id, subscribed_at, unsubscribed_at, list_id, created_at, updated_at
             FROM contacts WHERE id = $1",
            args
        ).await
        .map_err(|e| AppError::Internal(format!("Failed to fetch contact: {}", e)))?;

        Ok(contact)
    }

    async fn get_campaign_contacts(database: &Database, campaign_id: Uuid, organization_id: &str) -> Result<Vec<crate::models::Contact>, AppError> {
        let schema_name = database.get_schema_for_organization(organization_id).await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        // Get contact list IDs for this campaign
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);

        let contact_list_ids: Vec<(Uuid,)> = database.fetch_all_in_schema_with_args(
            &schema_name,
            "SELECT cl.id FROM contact_lists cl
             INNER JOIN campaign_contact_lists ccl ON cl.id = ccl.contact_list_id
             WHERE ccl.campaign_id = $1",
            args
        ).await
        .map_err(|e| AppError::Internal(format!("Failed to fetch contact lists: {}", e)))?;

        if contact_list_ids.is_empty() {
            return Ok(vec![]);
        }

        let list_ids: Vec<Uuid> = contact_list_ids.into_iter().map(|(id,)| id).collect();

        // Get contacts from these lists
        let mut contacts = Vec::new();
        for list_id in list_ids {
            let mut args = sqlx::postgres::PgArguments::default();
            args.add(list_id);

            let list_contacts: Vec<crate::models::Contact> = database.fetch_all_in_schema_with_args(
                &schema_name,
                "SELECT id, email, first_name, last_name, company, job_title, tags, custom_fields, status,
                        organization_id, subscribed_at, unsubscribed_at, list_id, created_at, updated_at
                 FROM contacts WHERE list_id = $1 AND status = 'active'",
                args
            ).await
            .map_err(|e| AppError::Internal(format!("Failed to fetch contacts: {}", e)))?;

            contacts.extend(list_contacts);
        }

        Ok(contacts)
    }

    async fn update_campaign_status(database: &Database, campaign_id: Uuid, organization_id: &str, status: &str) -> Result<(), AppError> {
        let schema_name = database.get_schema_for_organization(organization_id).await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(status);
        args.add(campaign_id);

        database.execute_in_schema_with_args(
            &schema_name,
            "UPDATE campaigns SET status = $1, updated_at = NOW() WHERE id = $2",
            args
        ).await
        .map_err(|e| AppError::Internal(format!("Failed to update campaign status: {}", e)))?;

        info!("Campaign {} status updated to {}", campaign_id, status);
        Ok(())
    }

    async fn record_email_sent(database: &Database, campaign_id: Uuid, contact_id: Uuid, organization_id: &str, message_id: String) -> Result<(), AppError> {
        let schema_name = database.get_schema_for_organization(organization_id).await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);
        args.add(contact_id);
        args.add("sent");
        args.add(message_id);

        database.execute_in_schema_with_args(
            &schema_name,
            "INSERT INTO campaign_sends (campaign_id, contact_id, status, tracking_pixel_url)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (campaign_id, contact_id) DO UPDATE SET
             status = $3, sent_at = NOW(), updated_at = NOW()",
            args
        ).await
        .map_err(|e| AppError::Internal(format!("Failed to record email sent: {}", e)))?;

        info!("Email sent recorded for campaign {} contact {}", campaign_id, contact_id);
        Ok(())
    }

    async fn record_email_failed(database: &Database, campaign_id: Uuid, contact_id: Uuid, organization_id: &str, error: &str) -> Result<(), AppError> {
        let schema_name = database.get_schema_for_organization(organization_id).await
            .map_err(|e| AppError::Internal(format!("Failed to get schema: {}", e)))?;

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);
        args.add(contact_id);
        args.add("failed");
        args.add(error);

        database.execute_in_schema_with_args(
            &schema_name,
            "INSERT INTO campaign_sends (campaign_id, contact_id, status)
             VALUES ($1, $2, $3)
             ON CONFLICT (campaign_id, contact_id) DO UPDATE SET
             status = $3, updated_at = NOW()",
            args
        ).await
        .map_err(|e| AppError::Internal(format!("Failed to record email failed: {}", e)))?;

        warn!("Email failed for campaign {} contact {}: {}", campaign_id, contact_id, error);
        Ok(())
    }

    fn personalize_content(content: &str, contact: &EmailJob) -> String {
        let mut personalized = content.to_string();

        // Replace merge tags with contact data
        if let Some(first_name) = &contact.first_name {
            personalized = personalized.replace("{{first_name}}", first_name);
        }
        if let Some(last_name) = &contact.last_name {
            personalized = personalized.replace("{{last_name}}", last_name);
        }
        personalized = personalized.replace("{{email}}", &contact.email);

        if let Some(company) = &contact.company {
            personalized = personalized.replace("{{company}}", company);
        }
        if let Some(job_title) = &contact.job_title {
            personalized = personalized.replace("{{job_title}}", job_title);
        }

        personalized
    }
}
