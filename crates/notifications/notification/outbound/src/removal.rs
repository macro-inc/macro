//! Notifications about an entity deleted for good, inside the deleting
//! domain's transaction. Each recipient's copy goes with its notification.

#[cfg(test)]
mod test;

use entity_kind::EntityType;
use sqlx::PgConnection;

/// Delete every notification filed under one of `entities`. Returns how
/// many went.
#[tracing::instrument(name = "notification.delete_for_entities", skip_all, fields(%entity_type, entities = entities.len(), deleted = tracing::field::Empty), err)]
pub async fn delete_notifications_in(
    conn: &mut PgConnection,
    entity_type: EntityType,
    entities: &[String],
) -> Result<u64, sqlx::Error> {
    if entities.is_empty() {
        return Ok(0);
    }
    let kind: &str = entity_type.into();
    let deleted = sqlx::query!(
        "DELETE FROM notification WHERE event_item_type = $1 AND event_item_id = ANY($2)",
        kind,
        entities,
    )
    .execute(conn)
    .await?
    .rows_affected();
    tracing::Span::current().record("deleted", deleted);
    Ok(deleted)
}
