use config::{Config, ConfigError, File};
use serde::{Deserialize, Serialize};
use std::env;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub port: u16,
    pub database_url: String,
    pub redis_url: String,
    pub nats_url: String,
    pub jwt_secret: String,
    pub jwt_expiration: i64,
    pub argon2_secret: String,
    pub cors_allowed_origins: Vec<String>,
    pub smtp_server: String,
    pub smtp_port: u16,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<String>,
    pub environment: String,
    pub log_level: String,
}

impl AppConfig {
    pub fn load() -> Result<Self, ConfigError> {
        let mut builder = Config::builder()
            .add_source(File::with_name("config/default").required(false))
            .add_source(File::with_name(&format!("config/{}", env::var("RUN_ENV").unwrap_or_else(|_| "development".to_string()))).required(false))
            .add_source(config::Environment::with_prefix("BULKMAILX").separator("_"));

        // Set default values
        builder = builder
            .set_default("port", 3000)?
            .set_default("database_url", "postgres://bulkmailx:bulkmailx_password@localhost:5432/bulkmailx")?
            .set_default("redis_url", "redis://default:bulkmailx_redis_password@localhost:6379")?
            .set_default("nats_url", "nats://localhost:4222")?
            .set_default("jwt_secret", "your-super-secret-jwt-key-change-this-in-production")?
            .set_default("jwt_expiration", 86400)? // 24 hours
            .set_default("argon2_secret", "your-super-secret-argon2-key-change-this-in-production")?
            .set_default("cors_allowed_origins", vec!["http://localhost:3000", "http://localhost:3001"])?
            .set_default("smtp_server", "localhost")?
            .set_default("smtp_port", 25)?
            .set_default("environment", "development")?
            .set_default("log_level", "debug")?;

        let config = builder.build()?;

        config.try_deserialize()
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            port: 3000,
            database_url: "postgres://bulkmailx:bulkmailx_password@localhost:5432/bulkmailx".to_string(),
            redis_url: "redis://default:bulkmailx_redis_password@localhost:6379".to_string(),
            nats_url: "nats://localhost:4222".to_string(),
            jwt_secret: "your-super-secret-jwt-key-change-this-in-production".to_string(),
            jwt_expiration: 86400,
            argon2_secret: "your-super-secret-argon2-key-change-this-in-production".to_string(),
            cors_allowed_origins: vec!["http://localhost:3000".to_string(), "http://localhost:3001".to_string()],
            smtp_server: "localhost".to_string(),
            smtp_port: 25,
            smtp_username: None,
            smtp_password: None,
            environment: "development".to_string(),
            log_level: "debug".to_string(),
        }
    }
}
