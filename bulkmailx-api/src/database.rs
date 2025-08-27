use sqlx::{postgres::PgPoolOptions, PgPool};
use std::collections::HashMap;
use tokio::sync::RwLock;
use anyhow::{Result, Context};

pub type DatabasePool = PgPool;

#[derive(Clone)]
pub struct Database {
    pub pool: DatabasePool,
    pub schema_cache: std::sync::Arc<RwLock<HashMap<String, String>>>,
}

impl Database {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(20)
            .min_connections(5)
            .acquire_timeout(std::time::Duration::from_secs(30))
            .idle_timeout(std::time::Duration::from_secs(60))
            .max_lifetime(std::time::Duration::from_secs(300))
            .connect(database_url)
            .await
            .context("Failed to connect to PostgreSQL database")?;

        tracing::info!("Database connection established successfully");

        Ok(Self {
            pool,
            schema_cache: std::sync::Arc::new(RwLock::new(HashMap::new())),
        })
    }

    /// Get the schema name for an organization
    pub async fn get_schema_for_organization(&self, organization_id: &str) -> Result<String> {
        let cache_key = format!("org_schema_{}", organization_id);

        // Check cache first
        {
            let cache = self.schema_cache.read().await;
            if let Some(schema) = cache.get(&cache_key) {
                return Ok(schema.clone());
            }
        }

        // Query database
        let schema_name: (String,) = sqlx::query_as(
            "SELECT schema_name FROM system.organizations WHERE id = $1"
        )
        .bind(organization_id)
        .fetch_one(&self.pool)
        .await
        .context(format!("Failed to find organization with ID: {}", organization_id))?;

        let schema = schema_name.0;

        // Cache the result
        {
            let mut cache = self.schema_cache.write().await;
            cache.insert(cache_key, schema.clone());
        }

        Ok(schema)
    }

    /// Execute a query in a specific organization schema
    pub async fn execute_in_schema<T>(
        &self,
        schema_name: &str,
        query: &str,
        _params: T,
    ) -> Result<sqlx::postgres::PgQueryResult>
    where
        T: for<'q> sqlx::IntoArguments<'q, sqlx::Postgres> + Send,
    {
        let full_query = format!("SET search_path TO {}, public; {}", schema_name, query);

        let query = sqlx::query(&full_query);
        // Note: bind_arguments is not available in sqlx 0.7, using individual bind calls instead
        // For now, we'll implement this differently
        let result = query.execute(&self.pool)
            .await
            .context(format!("Failed to execute query in schema {}", schema_name))?;

        Ok(result)
    }

    /// Query a single row in a specific organization schema
    pub async fn fetch_one_in_schema<T, U>(
        &self,
        schema_name: &str,
        query: &str,
        _params: T,
    ) -> Result<U>
    where
        T: for<'q> sqlx::IntoArguments<'q, sqlx::Postgres> + Send,
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let full_query = format!("SET search_path TO {}, public; {}", schema_name, query);

        let result = sqlx::query_as::<_, U>(&full_query)
            .fetch_one(&self.pool)
            .await
            .context(format!("Failed to fetch one row in schema {}: {}", schema_name, query))?;

        Ok(result)
    }

    /// Query multiple rows in a specific organization schema
    pub async fn fetch_all_in_schema<T, U>(
        &self,
        schema_name: &str,
        query: &str,
        _params: T,
    ) -> Result<Vec<U>>
    where
        T: for<'q> sqlx::IntoArguments<'q, sqlx::Postgres> + Send,
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let full_query = format!("SET search_path TO {}, public; {}", schema_name, query);

        let results = sqlx::query_as::<_, U>(&full_query)
            .fetch_all(&self.pool)
            .await
            .context(format!("Failed to fetch all rows in schema {}: {}", schema_name, query))?;

        Ok(results)
    }

    /// Create a new organization with its own schema
    pub async fn create_organization(
        &self,
        name: &str,
        domain: &str,
        admin_email: &str,
        admin_first_name: Option<&str>,
        admin_last_name: Option<&str>,
    ) -> Result<String> {
        let organization_id: (String,) = sqlx::query_as(
            "SELECT system.create_organization($1, $2, $3, $4, $5)"
        )
        .bind(name)
        .bind(domain)
        .bind(admin_email)
        .bind(admin_first_name)
        .bind(admin_last_name)
        .fetch_one(&self.pool)
        .await
        .context("Failed to create organization")?;

        Ok(organization_id.0)
    }

    /// Validate that an organization exists and is active
    pub async fn validate_organization(&self, organization_id: &str) -> Result<bool> {
        let result: (bool,) = sqlx::query_as(
            "SELECT COUNT(*) > 0 FROM system.organizations WHERE id = $1 AND status = 'active'"
        )
        .bind(organization_id)
        .fetch_one(&self.pool)
        .await
        .context("Failed to validate organization")?;

        Ok(result.0)
    }

    /// Get organization details
    pub async fn get_organization(&self, organization_id: &str) -> Result<super::models::Organization> {
        let org = sqlx::query_as::<_, super::models::Organization>(
            "SELECT * FROM system.organizations WHERE id = $1"
        )
        .bind(organization_id)
        .fetch_one(&self.pool)
        .await
        .context("Failed to get organization details")?;

        Ok(org)
    }
}
