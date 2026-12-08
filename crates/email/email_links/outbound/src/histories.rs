//! Where a Gmail link's incremental sync resumes.

use doppleganger::Mirror;
use email_types::gmail::history::{GmailHistory, GmailHistoryDb};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::error::EmailLinksError;
use crate::types::DbUserProvider;

#[tracing::instrument(skip(pool, email_address), err)]
pub(crate) async fn fetch_history_id_for_link(
    pool: &PgPool,
    email_address: &str,
    provider: email_types::service::link::UserProvider,
) -> Result<Option<String>, EmailLinksError> {
    if email_address.is_empty() {
        return Err(EmailLinksError::Empty("Email address"));
    }

    let normalized_email = email_address.to_lowercase();
    let db_provider = DbUserProvider::mirror(provider);

    let result = sqlx::query!(
        r#"
        SELECT gh.history_id
        FROM email_links l
        LEFT JOIN email_gmail_histories gh ON l.id = gh.link_id
        WHERE l.email_address = $1 AND l.provider = $2
        "#,
        normalized_email,
        db_provider as _
    )
    .fetch_optional(pool)
    .await?;

    // Extract the history_id field from the result
    Ok(result.map(|r| r.history_id))
}

/// Stores the history id a Gmail link's next incremental sync starts from,
/// through the caller's pool, connection or transaction.
#[tracing::instrument(skip(executor), err)]
pub async fn upsert_gmail_history<'e, E>(
    executor: E,
    link_id: Uuid,
    history_id: &str,
) -> Result<(), EmailLinksError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let service_history = GmailHistory {
        link_id,
        history_id: history_id.to_string(),
        created_at: Default::default(), // unused
        updated_at: Default::default(), // unused
    };

    let db_history: GmailHistoryDb = service_history.into();

    sqlx::query!(
        r#"
        INSERT INTO email_gmail_histories (link_id, history_id, updated_at)
        VALUES ($1, $2, NOW())
        ON CONFLICT (link_id)
        DO UPDATE SET
            history_id = EXCLUDED.history_id,
            updated_at = NOW()
        "#,
        db_history.link_id,
        db_history.history_id
    )
    .execute(executor)
    .await?;

    Ok(())
}
