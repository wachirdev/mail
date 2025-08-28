use crate::{
    models::{Campaign, Contact, Template, ApiResponse},
    database::Database,
    utils::errors::AppError,
};
use uuid::Uuid;
use lettre::{
    message::header::ContentType,
    transport::smtp::{
        authentication::Credentials,
        client::{Tls, TlsParameters},
    },
    Message, SmtpTransport, Transport,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::{info, warn, error};
use sqlx::Arguments;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub encryption: SmtpEncryption,
    pub from_email: String,
    pub from_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SmtpEncryption {
    None,
    Tls,
    StartTls,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailSendResult {
    pub contact_id: String,
    pub email: String,
    pub status: EmailSendStatus,
    pub message_id: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EmailSendStatus {
    Sent,
    Failed,
    Bounced,
    Deferred,
}

pub struct SmtpService {
    config: SmtpConfig,
    transport: SmtpTransport,
}

impl SmtpService {
    pub fn new(config: SmtpConfig) -> Result<Self, AppError> {
        let mut transport_builder = SmtpTransport::relay(&config.host)
            .map_err(|e| AppError::Internal(format!("Failed to create SMTP transport: {}", e)))?;

        // Configure port
        transport_builder = transport_builder.port(config.port);

        // Configure authentication if credentials provided
        if let (Some(username), Some(password)) = (&config.username, &config.password) {
            if !username.is_empty() && !password.is_empty() {
                transport_builder = transport_builder.credentials(Credentials::new(
                    username.clone(),
                    password.clone(),
                ));
            }
        }

        // Configure encryption
        transport_builder = match config.encryption {
            SmtpEncryption::None => transport_builder,
            SmtpEncryption::StartTls => transport_builder.tls(Tls::Required(
                TlsParameters::new(config.host.clone())
                    .map_err(|e| AppError::Internal(format!("Failed to configure TLS: {}", e)))?
            )),
            SmtpEncryption::Tls => transport_builder.tls(Tls::Wrapper(
                TlsParameters::new(config.host.clone())
                    .map_err(|e| AppError::Internal(format!("Failed to configure TLS: {}", e)))?
            )),
        };

        let transport = transport_builder.build();
        Ok(Self { config, transport })
    }

    /// Create default Mailcow SMTP configuration
    pub fn default_mailcow_config() -> SmtpConfig {
        SmtpConfig {
            host: "mailcow-postfix".to_string(),
            port: 587,
            username: None, // No auth for local delivery
            password: None,
            encryption: SmtpEncryption::StartTls,
            from_email: "noreply@bulkmailx.local".to_string(),
            from_name: "BulkMailX".to_string(),
        }
    }

    /// Send a single email
    pub async fn send_email(
        &self,
        to_email: &str,
        to_name: Option<&str>,
        subject: &str,
        html_content: &str,
        text_content: Option<&str>,
        custom_headers: Option<HashMap<String, String>>,
    ) -> Result<String, AppError> {
        let from_address = format!("{} <{}>", self.config.from_name, self.config.from_email)
            .parse()
            .map_err(|e| AppError::Internal(format!("Invalid from address: {}", e)))?;

        let to_address = match to_name {
            Some(name) => format!("{} <{}>", name, to_email),
            None => to_email.to_string(),
        }
        .parse()
        .map_err(|e| AppError::Internal(format!("Invalid to address: {}", e)))?;

        // Build email with content
        let email = if let Some(text) = text_content {
            Message::builder()
                .from(from_address)
                .to(to_address)
                .subject(subject)
                .multipart(
                    lettre::message::MultiPart::alternative()
                        .singlepart(
                            lettre::message::SinglePart::builder()
                                .header(ContentType::TEXT_PLAIN)
                                .body(text.to_string()),
                        )
                        .singlepart(
                            lettre::message::SinglePart::builder()
                                .header(ContentType::TEXT_HTML)
                                .body(html_content.to_string()),
                        ),
                )
                .map_err(|e| AppError::Internal(format!("Failed to build email: {}", e)))?
        } else {
            Message::builder()
                .from(from_address)
                .to(to_address)
                .subject(subject)
                .header(ContentType::TEXT_HTML)
                .body(html_content.to_string())
                .map_err(|e| AppError::Internal(format!("Failed to build email: {}", e)))?
        };

        // Send the email
        let result = self.transport.send(&email);
        match result {
            Ok(response) => {
                let message_id = format!("msg_{}", uuid::Uuid::new_v4());
                info!("Email sent successfully to {}: {}", to_email, message_id);
                Ok(message_id)
            }
            Err(e) => {
                error!("Failed to send email to {}: {}", to_email, e);
                Err(AppError::Internal(format!("SMTP send failed: {}", e)))
            }
        }
    }

    /// Send campaign email to a contact
    pub async fn send_campaign_email(
        &self,
        campaign: &Campaign,
        contact: &Contact,
        html_content: &str,
        text_content: Option<&str>,
        merge_tags: HashMap<String, String>,
    ) -> Result<EmailSendResult, AppError> {
        let mut custom_headers = HashMap::new();

        // Add tracking headers
        custom_headers.insert("X-Campaign-ID".to_string(), campaign.id.to_string());
        custom_headers.insert("X-Contact-ID".to_string(), contact.id.to_string());
        custom_headers.insert("X-Organization-ID".to_string(), contact.organization_id.to_string());

        // Add List-Unsubscribe header
        let unsubscribe_token = self.generate_unsubscribe_token(&contact.id, &campaign.id);
        let unsubscribe_url = format!(
            "https://api.bulkmailx.local/unsubscribe?token={}",
            unsubscribe_token
        );
        custom_headers.insert("List-Unsubscribe".to_string(), format!("<{}>", unsubscribe_url));

        // Personalize subject and content with merge tags
        let personalized_subject = self.replace_merge_tags(&campaign.subject, &merge_tags);
        let personalized_html = self.replace_merge_tags(html_content, &merge_tags);

        match self.send_email(
            &contact.email,
            Some(&contact.first_name.clone().unwrap_or_default()),
            &personalized_subject,
            &personalized_html,
            text_content,
            Some(custom_headers),
        ).await {
            Ok(message_id) => {
                Ok(EmailSendResult {
                    contact_id: contact.id.to_string(),
                    email: contact.email.clone(),
                    status: EmailSendStatus::Sent,
                    message_id: Some(message_id),
                    error_message: None,
                })
            }
            Err(e) => {
                warn!("Failed to send campaign email to {}: {}", contact.email, e);
                Ok(EmailSendResult {
                    contact_id: contact.id.to_string(),
                    email: contact.email.clone(),
                    status: EmailSendStatus::Failed,
                    message_id: None,
                    error_message: Some(e.to_string()),
                })
            }
        }
    }

    /// Send bulk campaign emails
    pub async fn send_bulk_campaign(
        &self,
        campaign: &Campaign,
        contacts: &[Contact],
        html_content: &str,
        text_content: Option<&str>,
        merge_tags_map: HashMap<String, HashMap<String, String>>,
    ) -> Vec<EmailSendResult> {
        let mut results = Vec::new();

        for contact in contacts {
            let merge_tags = merge_tags_map.get(&contact.id.to_string())
                .cloned()
                .unwrap_or_default();

            let result = self.send_campaign_email(
                campaign,
                contact,
                html_content,
                text_content,
                merge_tags,
            ).await;

            match result {
                Ok(send_result) => results.push(send_result),
                Err(e) => {
                    error!("Error sending to {}: {}", contact.email, e);
                    results.push(EmailSendResult {
                        contact_id: contact.id.to_string(),
                        email: contact.email.clone(),
                        status: EmailSendStatus::Failed,
                        message_id: None,
                        error_message: Some(e.to_string()),
                    });
                }
            }

            // Small delay to avoid overwhelming the SMTP server
            tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        }

        results
    }

    /// Track email events (opens, clicks, etc.)
    pub async fn track_email_event(
        &self,
        campaign_id: Uuid,
        contact_id: Uuid,
        event_type: &str,
        metadata: Option<serde_json::Value>,
        database: &Database,
        schema: &str,
    ) -> Result<(), AppError> {
        use chrono::Utc;

        let event_id = Uuid::new_v4();
        let occurred_at = Utc::now();

        // Insert event into database
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(event_id);
        args.add(campaign_id);
        args.add(contact_id);
        args.add(event_type);
        args.add(occurred_at);
        args.add(&metadata);

        database
            .execute_in_schema_with_args(
                schema,
                "INSERT INTO email_events (id, campaign_id, contact_id, event_type, occurred_at, metadata)
                 VALUES ($1, $2, $3, $4, $5, $6)",
                args,
            )
            .await
            .map_err(|e| AppError::Database(sqlx::Error::Protocol(e.to_string())))?;

        // Update campaign metrics
        self.update_campaign_metrics(campaign_id, event_type, database, schema).await?;

        Ok(())
    }

    /// Update campaign metrics based on events
    async fn update_campaign_metrics(
        &self,
        campaign_id: Uuid,
        event_type: &str,
        database: &Database,
        schema: &str,
    ) -> Result<(), AppError> {
        let metric_column = match event_type {
            "opened" => "opens_count",
            "clicked" => "clicks_count",
            "bounced" => "bounces_count",
            _ => return Ok(()), // Ignore unknown event types
        };

        let query = format!(
            "UPDATE campaigns SET {} = {} + 1 WHERE id = $1",
            metric_column, metric_column
        );

        let mut args = sqlx::postgres::PgArguments::default();
        args.add(campaign_id);

        database
            .execute_in_schema_with_args(schema, &query, args)
            .await
            .map_err(|e| AppError::Database(sqlx::Error::Protocol(e.to_string())))?;

        Ok(())
    }

    /// Validate unsubscribe token
    pub fn validate_unsubscribe_token(&self, token: &str, contact_id: Uuid, campaign_id: Uuid) -> bool {
        let expected_token = self.generate_unsubscribe_token(&contact_id, &campaign_id);
        expected_token == token
    }

    /// Process contact unsubscribe
    pub async fn unsubscribe_contact(
        &self,
        contact_id: Uuid,
        campaign_id: Uuid,
        database: &Database,
        schema: &str,
    ) -> Result<(), AppError> {
        use chrono::Utc;

        // Update contact status to unsubscribed
        let mut args = sqlx::postgres::PgArguments::default();
        args.add("unsubscribed"); // ContactStatus::Unsubscribed as string
        args.add(Utc::now());
        args.add(contact_id);

        database
            .execute_in_schema_with_args(
                schema,
                "UPDATE contacts SET status = $1, unsubscribed_at = $2 WHERE id = $3",
                args,
            )
            .await
            .map_err(|e| AppError::Database(sqlx::Error::Protocol(e.to_string())))?;

        // Log unsubscribe event
        self.track_email_event(
            campaign_id,
            contact_id,
            "unsubscribed",
            None,
            database,
            schema,
        ).await?;

        Ok(())
    }

    /// Generate unsubscribe token
    fn generate_unsubscribe_token(&self, contact_id: &Uuid, campaign_id: &Uuid) -> String {
        use hmac::{Hmac, Mac};
        use sha2::Sha256;
        use base64::{Engine as _, engine::general_purpose};

        let key = std::env::var("UNSUBSCRIBE_SECRET")
            .unwrap_or_else(|_| "bulkmailx_unsubscribe_secret".to_string());

        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes())
            .expect("HMAC can take key of any size");

        let payload = format!("{}:{}", contact_id.to_string(), campaign_id.to_string());
        mac.update(payload.as_bytes());

        let result = mac.finalize();
        let signature = result.into_bytes();

        general_purpose::STANDARD.encode(signature)
    }

    /// Replace merge tags in content
    fn replace_merge_tags(&self, content: &str, merge_tags: &HashMap<String, String>) -> String {
        let mut result = content.to_string();

        for (tag, value) in merge_tags {
            let placeholder = format!("{{{{{}}}}}", tag);
            result = result.replace(&placeholder, value);
        }

        result
    }

    /// Test SMTP connection
    pub async fn test_connection(&self) -> Result<(), AppError> {
        // Try to send a test email or verify connection
        // This is a simplified test - in production you might want more sophisticated testing
        info!("Testing SMTP connection to {}:{}", self.config.host, self.config.port);

        // For now, just log the test - in a real implementation you'd send a test email
        // or use SMTP NOOP command
        Ok(())
    }
}

impl Default for SmtpService {
    fn default() -> Self {
        Self::new(Self::default_mailcow_config())
            .expect("Failed to create default SMTP service")
    }
}
