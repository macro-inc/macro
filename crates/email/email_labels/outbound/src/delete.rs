use sqlx::types::Uuid;
use sqlx::{Executor, PgPool, Postgres};

/// Deletes a label from multiple messages at once
/// Returns the number of message-label associations that were deleted
pub async fn delete_message_labels_batch<'e, E>(
    executor: E,
    message_ids: &Vec<Uuid>,
    provider_label_id: &str,
    link_id: Uuid,
) -> anyhow::Result<usize>
where
    E: Executor<'e, Database = Postgres>,
{
    let result = sqlx::query!(
        r#"
        DELETE FROM email_message_labels
        WHERE 
            message_id = ANY($1) 
            AND label_id = (
                SELECT id FROM email_labels
                WHERE link_id = $2 AND provider_label_id = $3
            )
        "#,
        message_ids,
        link_id,
        provider_label_id
    )
    .execute(executor)
    .await?;

    let rows_affected = result.rows_affected() as usize;

    Ok(rows_affected)
}

/// delete one or more message labels
pub async fn delete_db_message_labels(
    tx: &mut sqlx::PgConnection,
    message_id: Uuid,
    provider_label_ids: &[String],
    link_id: Uuid,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        DELETE FROM email_message_labels
        WHERE message_id = $1
        AND label_id IN (
            SELECT id FROM email_labels
            WHERE link_id = $2 AND provider_label_id = ANY($3)
        )
        "#,
        message_id,
        link_id,
        &provider_label_ids
    )
    .execute(tx)
    .await?;

    Ok(())
}

pub async fn delete_label_relations_by_provider_ids(
    pool: &PgPool,
    link_id: Uuid,
    provider_label_ids: Vec<String>,
) -> anyhow::Result<u64> {
    let deleted_message_labels = sqlx::query!(
        r#"
        DELETE FROM email_message_labels
        WHERE label_id IN (
            SELECT id FROM email_labels
            WHERE link_id = $1 AND provider_label_id = ANY($2)
        )
        "#,
        link_id,
        &provider_label_ids
    )
    .execute(pool)
    .await?;

    Ok(deleted_message_labels.rows_affected())
}

/// Delete catalog rows for the supplied provider ids.
pub async fn delete_labels_by_provider_ids(
    pool: &PgPool,
    link_id: Uuid,
    provider_label_ids: Vec<String>,
) -> anyhow::Result<u64> {
    let result = sqlx::query!(
        r#"
        DELETE FROM email_labels
        WHERE link_id = $1 AND provider_label_id = ANY($2)
        "#,
        link_id,
        &provider_label_ids
    )
    .execute(pool)
    .await?;

    let rows_affected = result.rows_affected();

    Ok(rows_affected)
}
