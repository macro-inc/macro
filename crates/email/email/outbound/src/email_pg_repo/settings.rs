use sqlx::PgPool;
use uuid::Uuid;

use email_core::ports::LinkEmailSettings;

/// Fetch one inbox's signature settings, with `sender`'s own signature when
/// it is an alias that has one.
#[tracing::instrument(skip(pool, sender), err)]
pub(super) async fn fetch_email_settings(
    pool: &PgPool,
    link_id: Uuid,
    sender: &str,
) -> Result<LinkEmailSettings, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT
            s.signature_on_replies_forwards,
            s.signature,
            a.signature AS "sender_signature?"
        FROM
            email_settings s
            LEFT JOIN email_alias_signatures a ON a.link_id = s.link_id
                AND a.email_address = lower($2)
        WHERE
            s.link_id = $1
        "#,
        link_id,
        sender,
    )
    .fetch_one(pool)
    .await?;

    Ok(LinkEmailSettings {
        signature: row.signature,
        signature_on_replies_forwards: row.signature_on_replies_forwards,
        sender_signature: row.sender_signature,
    })
}
