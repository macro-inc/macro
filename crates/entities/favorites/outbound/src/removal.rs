//! Favorites of an entity deleted for good, inside the deleting domain's
//! transaction.

#[cfg(test)]
mod test;

use entity_kind::EntityType;
use sqlx::PgConnection;

/// Delete every user's favorite of `entities`. Returns how many went.
#[tracing::instrument(name = "favorites.delete_for_entities", skip_all, fields(%entity_type, entities = entities.len(), deleted = tracing::field::Empty), err)]
pub async fn delete_favorites_in(
    conn: &mut PgConnection,
    entity_type: EntityType,
    entities: &[String],
) -> Result<u64, sqlx::Error> {
    if entities.is_empty() {
        return Ok(0);
    }
    let kind: &str = entity_type.into();
    let deleted = sqlx::query!(
        "DELETE FROM favorite WHERE entity_type = $1 AND entity_id = ANY($2)",
        kind,
        entities,
    )
    .execute(conn)
    .await?
    .rows_affected();
    tracing::Span::current().record("deleted", deleted);
    Ok(deleted)
}
