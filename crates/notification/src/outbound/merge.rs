//! Notifications follow a merged entity to the one that stays, inside the
//! merging domain's transaction, so every read that finds them by entity (the
//! notifications inbox, an entity's unread state, mark-seen) finds them there.

#[cfg(test)]
mod test;

use model_entity::EntityType;
use sqlx::PgConnection;
use uuid::Uuid;

/// A notification a merge filed under the entity that stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefiledNotification {
    /// The notification.
    pub id: Uuid,
    /// The merged entity it, and each recipient's copy, was filed under.
    pub previous: String,
    /// The users whose copy of the entity moved with it, in order.
    pub recipients: Vec<String>,
}

/// File every notification about `sources` under `survivor`, and its
/// recipients' copies of the entity with it. A notification's kind, content
/// and recipients stay as they are.
#[tracing::instrument(name = "notification.merge", skip_all, fields(sources = sources.len(), refiled = tracing::field::Empty), err)]
pub async fn refile_notifications_in(
    conn: &mut PgConnection,
    entity_type: EntityType,
    sources: &[String],
    survivor: &str,
) -> Result<Vec<RefiledNotification>, sqlx::Error> {
    let entity_type: &str = entity_type.into();
    // `recipients` reaches each notification's rows through
    // idx_user_notification_notification.
    let rows = sqlx::query!(
        r#"WITH filed AS (
               SELECT id, event_item_id
               FROM notification
               WHERE event_item_type = $1 AND event_item_id = ANY($2)
           ), refiled AS (
               UPDATE notification n
               SET event_item_id = $3
               FROM filed
               WHERE n.id = filed.id
               RETURNING n.id, filed.event_item_id AS previous
           ), recipients AS (
               UPDATE user_notification un
               SET event_item_id = $3
               FROM refiled
               WHERE un.notification_id = refiled.id
               RETURNING un.notification_id, un.user_id
           )
           SELECT r.id AS "id!", r.previous AS "previous!",
                  COALESCE(
                      array_agg(rc.user_id ORDER BY rc.user_id) FILTER (WHERE rc.user_id IS NOT NULL),
                      '{}'
                  ) AS "recipients!"
           FROM refiled r
           LEFT JOIN recipients rc ON rc.notification_id = r.id
           GROUP BY r.id, r.previous
           ORDER BY r.id"#,
        entity_type,
        sources,
        survivor,
    )
    .fetch_all(conn)
    .await?;
    tracing::Span::current().record("refiled", rows.len());
    Ok(rows
        .into_iter()
        .map(|row| RefiledNotification {
            id: row.id,
            previous: row.previous,
            recipients: row.recipients,
        })
        .collect())
}
