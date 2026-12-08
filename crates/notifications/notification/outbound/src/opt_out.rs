//! PostgreSQL storage for users' account-wide notification opt-outs.

use macro_user_id::{email::Email, lowercased::Lowercase, user_id::MacroUserIdStr};
use notification_core::opt_out::OptOutRepository;
use rootcause::Report;
use sqlx::PgPool;

/// Adapter for the `user_mute_notification` and
/// `notification_email_unsubscribe` tables.
#[derive(Clone)]
pub struct PgOptOutRepository(pub PgPool);

impl OptOutRepository for PgOptOutRepository {
    async fn mute_all(&self, user: MacroUserIdStr<'_>) -> Result<(), Report> {
        sqlx::query!(
            r#"
        INSERT INTO user_mute_notification (user_id) VALUES ($1)
        ON CONFLICT (user_id) DO NOTHING
        "#,
            user.as_ref()
        )
        .execute(&self.0)
        .await?;

        Ok(())
    }

    async fn unmute_all(&self, user: MacroUserIdStr<'_>) -> Result<(), Report> {
        sqlx::query!(
            r#"
        DELETE FROM user_mute_notification WHERE user_id = $1
        "#,
            user.as_ref()
        )
        .execute(&self.0)
        .await?;

        Ok(())
    }

    async fn unsubscribe_email(&self, email: Email<Lowercase<'_>>) -> Result<(), Report> {
        sqlx::query!(
            r#"
        INSERT INTO notification_email_unsubscribe (email) VALUES ($1)
        ON CONFLICT (email) DO NOTHING
        "#,
            email.as_ref()
        )
        .execute(&self.0)
        .await?;

        Ok(())
    }
}

#[cfg(test)]
mod test;
