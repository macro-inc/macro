#[cfg(test)]
mod test;

use email_labels_core::reads::LabelledMessage;
use email_types::db;
use email_types::email::service::label;
use sqlx::PgPool;
use sqlx::types::Uuid;
use std::collections::HashMap;

/// Up to `limit` messages of `link_id` carrying the provider label, in message
/// id order after `after` (the nil id for the first page).
#[tracing::instrument(skip(pool, provider_label_id), err)]
pub async fn fetch_labelled_messages_page(
    pool: &PgPool,
    link_id: Uuid,
    provider_label_id: &str,
    after: Uuid,
    limit: i64,
) -> anyhow::Result<Vec<LabelledMessage>> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *tx)
        .await?;

    // The inner LIMIT and the OFFSET 0 fence keep one index range read and one
    // lookup per message of the page: with the tables joined, a generic plan
    // scans every mailbox's messages.
    let mut messages = sqlx::query_as!(
        LabelledMessage,
        r#"
        SELECT ml.message_id AS "message_id!", m.thread_id AS "thread_id!"
        FROM email_labels l
        CROSS JOIN LATERAL (
            SELECT ml.message_id
            FROM email_message_labels ml
            WHERE ml.label_id = l.id AND ml.message_id > $3
            ORDER BY ml.message_id
            LIMIT $4
        ) ml
        CROSS JOIN LATERAL (
            SELECT em.thread_id FROM email_messages em WHERE em.id = ml.message_id OFFSET 0
        ) m
        WHERE l.link_id = $1 AND l.provider_label_id = $2
        "#,
        link_id,
        provider_label_id,
        after,
        limit,
    )
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    messages.sort_by_key(|message| message.message_id);
    Ok(messages)
}

#[tracing::instrument(skip(pool), err)]
pub async fn fetch_message_labels(
    pool: &PgPool,
    message_db_id: Uuid,
) -> anyhow::Result<Vec<db::label::Label>> {
    let labels = sqlx::query_as!(
        db::label::Label,
        r#"
        SELECT
            l.id,
            l.link_id,
            l.provider_label_id,
            l.name,
            l.created_at,
            l.message_list_visibility as "message_list_visibility: _",
            l.label_list_visibility as "label_list_visibility: _",
            l.type as "type_: _"
        FROM email_effective_message_labels ml
        JOIN email_labels l ON ml.label_id = l.id
        WHERE ml.message_id = $1
        ORDER BY l.name
        "#,
        message_db_id
    )
    .fetch_all(pool)
    .await?;

    Ok(labels)
}

#[tracing::instrument(skip(executor), err)]
pub async fn fetch_message_labels_in_bulk<'e, E>(
    executor: E,
    message_ids: &[Uuid],
) -> anyhow::Result<HashMap<Uuid, Vec<db::label::Label>>>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    if message_ids.is_empty() {
        return Ok(HashMap::new());
    }

    struct BulkLabelQueryResult {
        message_id: Uuid,
        id: Uuid,
        link_id: Uuid,
        provider_label_id: String,
        name: String,
        created_at: chrono::DateTime<chrono::Utc>,
        message_list_visibility: db::label::MessageListVisibility,
        label_list_visibility: db::label::LabelListVisibility,
        type_: db::label::LabelType,
    }

    let results = sqlx::query_as!(
        BulkLabelQueryResult,
        r#"
        SELECT
            ml.message_id AS "message_id!",
            l.id,
            l.link_id,
            l.provider_label_id,
            l.name,
            l.created_at,
            l.message_list_visibility as "message_list_visibility: _",
            l.label_list_visibility as "label_list_visibility: _",
            l.type as "type_: _"
        FROM email_effective_message_labels ml
        JOIN email_labels l ON ml.label_id = l.id
        WHERE
            ml.message_id = ANY($1)
        ORDER BY ml.message_id
        "#,
        message_ids
    )
    .fetch_all(executor)
    .await?;

    let mut labels_map = HashMap::new();
    for row in results {
        // Create the final db::label::Label struct from the query result row.
        let label = db::label::Label {
            id: row.id,
            link_id: row.link_id,
            provider_label_id: row.provider_label_id,
            name: row.name,
            created_at: row.created_at,
            message_list_visibility: row.message_list_visibility,
            label_list_visibility: row.label_list_visibility,
            type_: row.type_,
        };

        labels_map
            .entry(row.message_id)
            .or_insert_with(Vec::new)
            .push(label);
    }

    Ok(labels_map)
}

#[tracing::instrument(skip(pool), err)]
pub async fn fetch_labels_by_link_id(
    pool: &PgPool,
    link_id: Uuid,
) -> anyhow::Result<Vec<label::Label>> {
    let db_labels = sqlx::query_as!(
        db::label::Label,
        r#"
        SELECT 
            id, 
            link_id, 
            provider_label_id, 
            name, 
            created_at,
            message_list_visibility as "message_list_visibility: _",
            label_list_visibility as "label_list_visibility: _",
            type as "type_: _"
        FROM email_labels
        WHERE link_id = $1 AND NOT EXISTS(SELECT 1 FROM email_mailbox_settings_work w WHERE w.link_id=email_labels.link_id
            AND w.kind='delete_label' AND w.resource_key=email_labels.provider_label_id AND w.completed_revision<w.revision)
        ORDER BY name
        "#,
        link_id
    )
    .fetch_all(pool)
    .await?;

    // Convert db::label::Label to service::label::Label
    let service_labels: Vec<label::Label> = db_labels.into_iter().map(Into::into).collect();

    Ok(service_labels)
}

#[tracing::instrument(skip(pool), err)]
pub async fn fetch_label_by_id(
    pool: &PgPool,
    label_id: Uuid,
    link_id: Uuid,
) -> anyhow::Result<Option<label::Label>> {
    let db_label = sqlx::query_as!(
        db::label::Label,
        r#"
        SELECT 
            id, 
            link_id, 
            provider_label_id, 
            name, 
            created_at,
            message_list_visibility as "message_list_visibility: _",
            label_list_visibility as "label_list_visibility: _",
            type as "type_: _"
        FROM email_labels
        WHERE id = $1 AND link_id = $2
        "#,
        label_id,
        link_id
    )
    .fetch_optional(pool)
    .await?;

    // Convert db::label::Label to service::label::Label if found
    let service_label = db_label.map(Into::into);

    Ok(service_label)
}

/// Messages among `message_ids` that gain `provider_label_id` when `add` is
/// true, or lose it when false.
#[tracing::instrument(skip(executor, message_ids), err)]
pub async fn messages_changing_label<'e, E>(
    executor: E,
    link_id: Uuid,
    message_ids: &[Uuid],
    provider_label_id: &str,
    add: bool,
) -> Result<Vec<Uuid>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query_scalar!(
        r#"
        SELECT m.id AS "id!"
        FROM unnest($1::uuid[]) AS m(id)
        WHERE EXISTS (
            SELECT 1 FROM email_effective_message_labels ml
            JOIN email_labels l ON l.id = ml.label_id
            WHERE ml.message_id = m.id AND l.link_id = $2 AND l.provider_label_id = $3
        ) <> $4
        "#,
        message_ids,
        link_id,
        provider_label_id,
        add,
    )
    .fetch_all(executor)
    .await
}

/// The message's stored provider label ids, without the effective-label
/// overlay.
pub async fn stored_provider_label_ids(
    conn: &mut sqlx::PgConnection,
    message_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    // The text matches the query `insert_message_with_tx` ran inline.
    sqlx::query_scalar!(
        r#"
            SELECT l.provider_label_id
            FROM email_message_labels ml
            JOIN email_labels l ON l.id = ml.label_id
            WHERE ml.message_id = $1
            "#,
        message_id,
    )
    .fetch_all(conn)
    .await
}
