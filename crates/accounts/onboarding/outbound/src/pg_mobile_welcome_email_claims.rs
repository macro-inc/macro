//! Postgres implementation of [`MobileWelcomeEmailClaims`], over the
//! `mobile_welcome_email` table.

use crate::pg_onboarding_repo::db_error;
use onboarding_core::ports::{MobileWelcomeEmailClaims, Result};
use sqlx::PgPool;

#[cfg(test)]
mod test;

/// Mobile welcome email claims stored in MacroDB, keyed by the lowercased
/// address.
#[derive(Clone)]
pub struct PgMobileWelcomeEmailClaims {
    pool: PgPool,
}

impl PgMobileWelcomeEmailClaims {
    /// Build the store on the MacroDB pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl MobileWelcomeEmailClaims for PgMobileWelcomeEmailClaims {
    #[tracing::instrument(skip_all, err)]
    async fn claim(&self, email: &str) -> Result<bool> {
        let email = email.to_lowercase();

        let result = sqlx::query!(
            r#"
            INSERT INTO mobile_welcome_email (email)
            VALUES ($1)
            ON CONFLICT (email) DO NOTHING
        "#,
            &email
        )
        .execute(&self.pool)
        .await
        .map_err(db_error)?;

        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(skip_all, err)]
    async fn release(&self, email: &str) -> Result<()> {
        let email = email.to_lowercase();

        sqlx::query!(
            r#"
            DELETE FROM mobile_welcome_email
            WHERE email = $1
        "#,
            &email
        )
        .execute(&self.pool)
        .await
        .map_err(db_error)?;

        Ok(())
    }
}
