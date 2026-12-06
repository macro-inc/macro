//! Postgres for the `/admin` page: sign-in state, and read-only counts across
//! all customers. The dashboard queries name their columns so that no token,
//! secret, or ciphertext column is ever read.

use sqlx::PgPool;

use super::storage;
use connect_admin::domain::{
    models::{AppCounts, CustomerCounts, CustomerMonth, NewSession, Totals, UserRow},
    ports::AdminStore,
};
use connect_core::domain::Error;

/// [`AdminStore`] over Connect's Postgres.
pub struct PgAdminStore {
    pool: PgPool,
}

impl PgAdminStore {
    /// The store over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Records one hit and returns the bucket's hits inside the window, this
    /// one included. Hits on a bucket take turns: without the lock, a burst of
    /// hits can all count each other and every one of them reads as over the
    /// limit, so a double click would deliver no code at all.
    async fn hit_throttle(&self, bucket: &str, window_secs: f64) -> Result<i64, sqlx::Error> {
        sqlx::query!(
            "DELETE FROM admin_login_throttle WHERE at < now() - make_interval(secs => $1)",
            window_secs,
        )
        .execute(&self.pool)
        .await?;
        let mut transaction = self.pool.begin().await?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            bucket
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            "INSERT INTO admin_login_throttle (bucket) VALUES ($1)",
            bucket
        )
        .execute(&mut *transaction)
        .await?;
        let hits = sqlx::query_scalar!(
            "SELECT count(*) AS \"count!\" FROM admin_login_throttle \
             WHERE bucket = $1 AND at >= now() - make_interval(secs => $2)",
            bucket,
            window_secs,
        )
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(hits)
    }

    /// Makes this the address's only usable code.
    async fn replace_code(
        &self,
        email: &str,
        salt: &[u8],
        code_hash: &[u8],
        lifetime_secs: f64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!("DELETE FROM admin_login_codes WHERE expires_at < now()")
            .execute(&self.pool)
            .await?;
        sqlx::query!(
            "INSERT INTO admin_login_codes (email, salt, code_hash, expires_at) \
             VALUES ($1, $2, $3, now() + make_interval(secs => $4)) \
             ON CONFLICT (email) DO UPDATE SET \
                 salt = EXCLUDED.salt, \
                 code_hash = EXCLUDED.code_hash, \
                 attempts = 0, \
                 expires_at = EXCLUDED.expires_at, \
                 consumed_at = NULL",
            email,
            salt,
            code_hash,
            lifetime_secs,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Spends one attempt on the address's live code and, if `matches` accepts
    /// it, consumes the code and creates the session. The row lock makes
    /// concurrent guesses take turns, and a wrong guess commits its attempt.
    /// `matches` receives the salt and the stored hash.
    async fn consume_code(
        &self,
        email: &str,
        max_attempts: i32,
        matches: impl FnOnce(&[u8], &[u8]) -> bool,
        session: NewSession<'_>,
    ) -> Result<bool, sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query!(
            "SELECT salt, code_hash FROM admin_login_codes \
             WHERE email = $1 AND consumed_at IS NULL AND expires_at > now() AND attempts < $2 \
             FOR UPDATE",
            email,
            max_attempts,
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let accepted = matches(&row.salt, &row.code_hash);
        sqlx::query!(
            "UPDATE admin_login_codes SET attempts = attempts + 1, \
             consumed_at = CASE WHEN $2 THEN now() END WHERE email = $1",
            email,
            accepted,
        )
        .execute(&mut *transaction)
        .await?;
        if accepted {
            sqlx::query!("DELETE FROM admin_sessions WHERE expires_at < now()")
                .execute(&mut *transaction)
                .await?;
            sqlx::query!(
                "INSERT INTO admin_sessions (token_hash, email, expires_at) \
                 VALUES ($1, $2, now() + make_interval(secs => $3))",
                session.token_hash,
                email,
                session.lifetime_secs,
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(accepted)
    }

    /// The signed-in address, if the session exists and hasn't expired.
    async fn session_email(&self, token_hash: &[u8]) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT email FROM admin_sessions WHERE token_hash = $1 AND expires_at > now()",
            token_hash,
        )
        .fetch_optional(&self.pool)
        .await
    }

    async fn delete_session(&self, token_hash: &[u8]) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "DELETE FROM admin_sessions WHERE token_hash = $1",
            token_hash
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn totals(&self) -> Result<Totals, sqlx::Error> {
        sqlx::query_as!(
            Totals,
            "SELECT \
                 (SELECT count(*) FROM customers) AS \"customers!\", \
                 (SELECT count(DISTINCT (customer_id, external_user_id)) FROM connections) AS \"users!\", \
                 (SELECT count(*) FROM connections) AS \"connections!\", \
                 (SELECT count(*) FROM connections WHERE status = 'needs_reauth') AS \"needs_reauth!\"",
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn app_counts(&self) -> Result<Vec<AppCounts>, sqlx::Error> {
        sqlx::query_as!(
            AppCounts,
            "SELECT app_id, \
                 count(*) FILTER (WHERE status = 'active') AS \"active!\", \
                 count(*) FILTER (WHERE status = 'needs_reauth') AS \"needs_reauth!\" \
             FROM connections GROUP BY app_id ORDER BY count(*) DESC, app_id",
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn customer_counts(&self) -> Result<Vec<CustomerCounts>, sqlx::Error> {
        sqlx::query_as!(
            CustomerCounts,
            "SELECT customers.name, \
                 count(DISTINCT connections.external_user_id) AS \"users!\", \
                 count(connections.id) AS \"connections!\" \
             FROM customers LEFT JOIN connections ON connections.customer_id = customers.id \
             GROUP BY customers.id, customers.name ORDER BY customers.name, customers.id",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Counts keys without reading them: no hash or prefix is selected.
    async fn customer_month(&self) -> Result<Vec<CustomerMonth>, sqlx::Error> {
        sqlx::query_as!(
            CustomerMonth,
            "WITH month AS ( \
                 SELECT date_trunc('month', now() AT TIME ZONE 'utc')::date AS start \
             ) \
             SELECT customers.name, customers.status, \
                 (SELECT count(*) FROM customer_api_keys \
                  WHERE customer_api_keys.customer_id = customers.id \
                      AND customer_api_keys.revoked_at IS NULL) AS \"active_keys!\", \
                 (SELECT count(*) FROM usage_users \
                  WHERE usage_users.customer_id = customers.id \
                      AND usage_users.period = month.start) AS \"active_users!\", \
                 (SELECT coalesce(sum(usage_daily.count), 0)::bigint FROM usage_daily \
                  WHERE usage_daily.customer_id = customers.id \
                      AND usage_daily.day >= month.start) AS \"requests!\" \
             FROM customers, month ORDER BY customers.name, customers.id",
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn users(
        &self,
        app_id: Option<&str>,
        status: Option<&str>,
        user: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<UserRow>, sqlx::Error> {
        sqlx::query_as!(
            UserRow,
            "SELECT customers.name AS customer, connections.external_user_id, connections.app_id, \
                 connections.status, connections.reauth_reason AS \"reauth_reason?\", \
                 connections.created_at AS connected_at, \
                 grants.access_token_expires_at AS \"token_expires_at?\" \
             FROM connections \
             JOIN customers ON customers.id = connections.customer_id \
             LEFT JOIN grants ON grants.connection_id = connections.id \
             WHERE ($1::text IS NULL OR connections.app_id = $1) \
                 AND ($2::text IS NULL OR connections.status = $2) \
                 AND ($3::text IS NULL \
                     OR strpos(lower(connections.external_user_id), lower($3)) > 0) \
             ORDER BY connections.created_at DESC, connections.id DESC \
             LIMIT $4 OFFSET $5",
            app_id,
            status,
            user,
            limit,
            offset,
        )
        .fetch_all(&self.pool)
        .await
    }
}

#[async_trait::async_trait]
impl AdminStore for PgAdminStore {
    async fn hit_throttle(&self, bucket: &str, window_secs: f64) -> Result<i64, Error> {
        PgAdminStore::hit_throttle(self, bucket, window_secs)
            .await
            .map_err(storage)
    }

    async fn replace_code(
        &self,
        email: &str,
        salt: &[u8],
        code_hash: &[u8],
        lifetime_secs: f64,
    ) -> Result<(), Error> {
        PgAdminStore::replace_code(self, email, salt, code_hash, lifetime_secs)
            .await
            .map_err(storage)
    }

    async fn consume_code(
        &self,
        email: &str,
        max_attempts: i32,
        matches: &(dyn for<'a, 'b> Fn(&'a [u8], &'b [u8]) -> bool + Send + Sync),
        session: NewSession<'_>,
    ) -> Result<bool, Error> {
        PgAdminStore::consume_code(
            self,
            email,
            max_attempts,
            |salt: &[u8], code_hash: &[u8]| matches(salt, code_hash),
            session,
        )
        .await
        .map_err(storage)
    }

    async fn session_email(&self, token_hash: &[u8]) -> Result<Option<String>, Error> {
        PgAdminStore::session_email(self, token_hash)
            .await
            .map_err(storage)
    }

    async fn delete_session(&self, token_hash: &[u8]) -> Result<(), Error> {
        PgAdminStore::delete_session(self, token_hash)
            .await
            .map_err(storage)
    }

    async fn totals(&self) -> Result<Totals, Error> {
        PgAdminStore::totals(self).await.map_err(storage)
    }

    async fn app_counts(&self) -> Result<Vec<AppCounts>, Error> {
        PgAdminStore::app_counts(self).await.map_err(storage)
    }

    async fn customer_counts(&self) -> Result<Vec<CustomerCounts>, Error> {
        PgAdminStore::customer_counts(self).await.map_err(storage)
    }

    async fn customer_month(&self) -> Result<Vec<CustomerMonth>, Error> {
        PgAdminStore::customer_month(self).await.map_err(storage)
    }

    async fn users(
        &self,
        app_id: Option<&str>,
        status: Option<&str>,
        user: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<UserRow>, Error> {
        PgAdminStore::users(self, app_id, status, user, limit, offset)
            .await
            .map_err(storage)
    }
}
