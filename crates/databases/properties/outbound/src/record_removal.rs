//! The values a record deleted for good held itself, inside the deleting
//! domain's transaction. References other entities hold to it stay, and read
//! as unavailable.

#[cfg(test)]
mod test;

use properties_types::EntityType;
use sqlx::PgConnection;

/// Delete every value `entity_ids` hold. Returns how many went.
#[tracing::instrument(name = "properties.delete_record_values", skip_all, fields(%entity_type, entities = entity_ids.len(), deleted = tracing::field::Empty), err)]
pub async fn delete_entity_values_in(
    conn: &mut PgConnection,
    entity_type: EntityType,
    entity_ids: &[String],
) -> Result<u64, sqlx::Error> {
    if entity_ids.is_empty() {
        return Ok(0);
    }
    let deleted = sqlx::query!(
        "DELETE FROM entity_properties WHERE entity_type = $1 AND entity_id = ANY($2)",
        entity_type as EntityType,
        entity_ids,
    )
    .execute(conn)
    .await?
    .rows_affected();
    tracing::Span::current().record("deleted", deleted);
    Ok(deleted)
}
