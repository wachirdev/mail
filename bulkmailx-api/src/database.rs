use sqlx::{postgres::PgPoolOptions, PgPool, Arguments};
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

        // Parse organization_id as UUID
        let org_uuid = organization_id.parse::<uuid::Uuid>()
            .context("Invalid organization ID format")?;

        // Query database
        let schema_name: (String,) = sqlx::query_as(
            "SELECT schema_name FROM system.organizations WHERE id = $1"
        )
        .bind(org_uuid)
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
    ) -> Result<sqlx::postgres::PgQueryResult> {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let result = sqlx::query(query)
            .execute(&mut *tx)
            .await
            .context(format!("Failed to execute query in schema {}", schema_name))?;

        tx.commit().await.context("Failed to commit transaction")?;
        Ok(result)
    }

    /// Execute a parameterized query in a specific organization schema using PgArguments
    pub async fn execute_in_schema_with_args(
        &self,
        schema_name: &str,
        query: &str,
        args: sqlx::postgres::PgArguments,
    ) -> Result<sqlx::postgres::PgQueryResult> {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let result = sqlx::query_with(query, args)
            .execute(&mut *tx)
            .await
            .context(format!("Failed to execute query in schema {}", schema_name))?;

        tx.commit().await.context("Failed to commit transaction")?;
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
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let result = sqlx::query_as::<_, U>(query)
            .fetch_one(&mut *tx)
            .await
            .context(format!("Failed to fetch one row in schema {}: {}", schema_name, query))?;

        tx.commit().await.context("Failed to commit transaction")?;

        Ok(result)
    }

    /// Fetch a single row with PgArguments
    pub async fn fetch_one_in_schema_with_args<U>(
        &self,
        schema_name: &str,
        query: &str,
        args: sqlx::postgres::PgArguments,
    ) -> Result<U>
    where
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let result = sqlx::query_as_with::<_, U, _>(query, args)
            .fetch_one(&mut *tx)
            .await
            .context(format!("Failed to fetch one row in schema {}: {}", schema_name, query))?;

        tx.commit().await.context("Failed to commit transaction")?;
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
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let results = sqlx::query_as::<_, U>(query)
            .fetch_all(&mut *tx)
            .await
            .context(format!("Failed to fetch all rows in schema {}: {}", schema_name, query))?;

        tx.commit().await.context("Failed to commit transaction")?;

        Ok(results)
    }

    /// Fetch multiple rows with PgArguments
    pub async fn fetch_all_in_schema_with_args<U>(
        &self,
        schema_name: &str,
        query: &str,
        args: sqlx::postgres::PgArguments,
    ) -> Result<Vec<U>>
    where
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let results = sqlx::query_as_with::<_, U, _>(query, args)
            .fetch_all(&mut *tx)
            .await
            .context(format!("Failed to fetch all rows in schema {}: {}", schema_name, query))?;

        tx.commit().await.context("Failed to commit transaction")?;
        Ok(results)
    }

    /// Query an optional row in a specific organization schema
    pub async fn fetch_optional_in_schema<T, U>(
        &self,
        schema_name: &str,
        query: &str,
        _params: T,
    ) -> Result<Option<U>>
    where
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let result = sqlx::query_as::<_, U>(query)
            .fetch_optional(&mut *tx)
            .await
            .context(format!("Failed to fetch optional row in schema {}: {}", schema_name, query))?;

        tx.commit().await.context("Failed to commit transaction")?;

        Ok(result)
    }

    /// Fetch an optional row with PgArguments
    pub async fn fetch_optional_in_schema_with_args<U>(
        &self,
        schema_name: &str,
        query: &str,
        args: sqlx::postgres::PgArguments,
    ) -> Result<Option<U>>
    where
        U: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        let mut tx = self
            .pool
            .begin()
            .await
            .context("Failed to begin transaction")?;

        sqlx::query(&format!("SET LOCAL search_path TO {}, public", schema_name))
            .execute(&mut *tx)
            .await
            .context("Failed to set search_path")?;

        let result = sqlx::query_as_with::<_, U, _>(query, args)
            .fetch_optional(&mut *tx)
            .await
            .context(format!("Failed to fetch optional row in schema {}: {}", schema_name, query))?;

        tx.commit().await.context("Failed to commit transaction")?;
        Ok(result)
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
        let organization_id: (uuid::Uuid,) = sqlx::query_as(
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

        Ok(organization_id.0.to_string())
    }

    /// Validate that an organization exists and is active
    pub async fn validate_organization(&self, organization_id: &str) -> Result<bool> {
        let org_uuid = organization_id.parse::<uuid::Uuid>()
            .context("Invalid organization ID format")?;
        
        let result: (bool,) = sqlx::query_as(
            "SELECT COUNT(*) > 0 FROM system.organizations WHERE id = $1 AND status = 'active'"
        )
        .bind(org_uuid)
        .fetch_one(&self.pool)
        .await
        .context("Failed to validate organization")?;

        Ok(result.0)
    }

    /// Get organization details
    pub async fn get_organization(&self, organization_id: &str) -> Result<super::models::Organization> {
        let org_uuid = organization_id.parse::<uuid::Uuid>()
            .context("Invalid organization ID format")?;
        
        let org = sqlx::query_as::<_, super::models::Organization>(
            "SELECT * FROM system.organizations WHERE id = $1"
        )
        .bind(org_uuid)
        .fetch_one(&self.pool)
        .await
        .context("Failed to get organization details")?;

        Ok(org)
    }

    /// Find user by email in the system.users table
    pub async fn find_user_by_email(&self, email: &str) -> Result<Option<(String, String, String)>, anyhow::Error> {
        let result: Option<(uuid::Uuid, String, uuid::Uuid)> = sqlx::query_as(
            "SELECT id, password_hash, organization_id FROM system.users WHERE email = $1 AND status = 'active'"
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;

        Ok(result.map(|(id, pass, org)| (id.to_string(), pass, org.to_string())))
    }

    /// Create a new user in the system.users table
    pub async fn create_system_user(
        &self,
        email: &str,
        password_hash: &str,
        first_name: Option<&str>,
        last_name: Option<&str>,
        organization_id: &str,
    ) -> Result<String, anyhow::Error> {
        let org_uuid = organization_id.parse::<uuid::Uuid>()
            .context("Invalid organization ID format")?;
        
        let user_id: uuid::Uuid = sqlx::query_scalar(
            "INSERT INTO system.users (email, password_hash, first_name, last_name, organization_id, role, status)
             VALUES ($1, $2, $3, $4, $5, 'marketer', 'active')
             RETURNING id"
        )
        .bind(email)
        .bind(password_hash)
        .bind(first_name)
        .bind(last_name)
        .bind(org_uuid)
        .fetch_one(&self.pool)
        .await?;

        Ok(user_id.to_string())
    }

    /// Create user in organization schema
    pub async fn create_organization_user(
        &self,
        schema_name: &str,
        user_id: &str,
        email: &str,
        first_name: Option<&str>,
        last_name: Option<&str>,
        role: &str,
    ) -> Result<(), anyhow::Error> {
        let user_uuid = user_id.parse::<uuid::Uuid>()?;
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(user_uuid);
        args.add(email);
        args.add(first_name);
        args.add(last_name);
        args.add(role);

        self.execute_in_schema_with_args(
            schema_name,
            "INSERT INTO users (id, email, first_name, last_name, role, status)
             VALUES ($1, $2, $3, $4, $5, 'active')",
            args,
        )
        .await?;

        Ok(())
    }

    /// Update user's last login time
    pub async fn update_last_login(&self, schema_name: &str, user_id: &str) -> Result<(), anyhow::Error> {
        let user_uuid = user_id.parse::<uuid::Uuid>()?;
        let mut args = sqlx::postgres::PgArguments::default();
        args.add(user_uuid);

        self.execute_in_schema_with_args(
            schema_name,
            "UPDATE users SET last_login_at = NOW(), updated_at = NOW() WHERE id = $1",
            args,
        )
        .await?;

        Ok(())
    }
}
