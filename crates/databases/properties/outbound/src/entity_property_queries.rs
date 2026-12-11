//! General entity property query helpers.

#[cfg(test)]
mod test;

use anyhow::Context as _;
use properties_types::service::{entity_property::EntityProperty, property_value::PropertyValue};
use properties_types::{EntityReference, EntityType};
use sqlx::{Pool, Postgres};
use std::collections::HashMap;
use uuid::Uuid;

use super::query_error::PropertyQueryError;
use super::status_facts;
use system_properties_core::model::SystemPropertyKey;

use properties_core::error::InvalidStoredPropertyValue;
use properties_core::model::{
    EntityPropertyMutationSnapshot, EntityPropertyOptionSelection, EntityPropertyOptionUpdate,
};

pub(super) fn decode_stored_property_value(
    value: Option<serde_json::Value>,
) -> anyhow::Result<Option<PropertyValue>> {
    value
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value(value).context(InvalidStoredPropertyValue))
        .transpose()
}

/// Read only requested definitions on one entity through the assignment key.
/// An ordered composite-key seek avoids definition-wide scans under stale statistics.
pub async fn get_entity_property_values(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    property_ids: &[Uuid],
) -> anyhow::Result<HashMap<Uuid, PropertyValue>> {
    if property_ids.is_empty() {
        return Ok(HashMap::new());
    }

    // Seek one row in composite-index order, then reject a non-matching successor.
    // Pushing equality inside the seek lets stale statistics choose a definition-wide scan.
    let rows = sqlx::query!(
        r#"
        SELECT hit.property_definition_id AS "property_definition_id!", hit.values AS "values: serde_json::Value"
        FROM unnest($1::uuid[]) AS ids(property_definition_id)
        CROSS JOIN LATERAL (
            SELECT ep.entity_id, ep.entity_type, ep.property_definition_id, ep.values
            FROM entity_properties ep
            WHERE (ep.entity_id, ep.entity_type, ep.property_definition_id)
                >= ($2::text, $3::property_entity_type, ids.property_definition_id)
            ORDER BY ep.entity_id, ep.entity_type, ep.property_definition_id
            LIMIT 1
        ) hit
        WHERE hit.entity_id = $2::text
          AND hit.entity_type = $3::property_entity_type
          AND hit.property_definition_id = ids.property_definition_id
        "#,
        property_ids,
        entity_id,
        entity_type as EntityType,
    )
    .fetch_all(pool)
    .await?;

    let mut values = HashMap::with_capacity(rows.len());
    for row in rows {
        if let Some(value) = decode_stored_property_value(row.values)? {
            values.insert(row.property_definition_id, value);
        }
    }
    Ok(values)
}

pub(super) struct EntityPropertyMutationRow {
    pub(super) id: Uuid,
    pub(super) entity_id: String,
    pub(super) entity_type: EntityType,
    pub(super) property_definition_id: Uuid,
    pub(super) value: Option<serde_json::Value>,
    pub(super) previous: Option<serde_json::Value>,
    pub(super) created_at: chrono::DateTime<chrono::Utc>,
    pub(super) updated_at: chrono::DateTime<chrono::Utc>,
}

impl EntityPropertyMutationRow {
    pub(super) fn into_snapshot(self) -> Result<EntityPropertyMutationSnapshot, serde_json::Error> {
        let value = match self.value {
            Some(value) if !value.is_null() => Some(serde_json::from_value(value)?),
            Some(_) | None => None,
        };
        // The pre-write value supports display metadata and change triggers.
        // Treat undecodable legacy values as absent so a mutation can fix them.
        let previous_value = self
            .previous
            .filter(|value| !value.is_null())
            .and_then(|value| serde_json::from_value(value).ok());

        Ok(EntityPropertyMutationSnapshot {
            property: EntityProperty {
                id: self.id,
                entity_id: self.entity_id,
                entity_type: self.entity_type,
                property_definition_id: self.property_definition_id,
                created_at: self.created_at,
                updated_at: self.updated_at,
            },
            value,
            previous_value,
        })
    }
}

/// What entities of one type hold, inside a caller's transaction: every
/// property with a value, or only those of `definitions` when given.
/// Undecodable values are left out.
pub async fn entity_values_in_transaction(
    tx: &mut sqlx::PgConnection,
    entity_type: EntityType,
    entity_ids: &[String],
    definitions: Option<&[Uuid]>,
) -> Result<Vec<(String, Uuid, PropertyValue)>, PropertyQueryError> {
    if entity_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query!(
        r#"
        SELECT entity_id, property_definition_id, values as "values: serde_json::Value"
        FROM entity_properties
        WHERE entity_type = $1 AND entity_id = ANY($2)
          AND ($3::uuid[] IS NULL OR property_definition_id = ANY($3))
          AND values IS NOT NULL
        "#,
        entity_type as EntityType,
        entity_ids,
        definitions as Option<&[Uuid]>,
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let value = row.values.filter(|value| !value.is_null())?;
            let value = serde_json::from_value(value).ok()?;
            Some((row.entity_id, row.property_definition_id, value))
        })
        .collect())
}

/// Set one property on many entities of one type inside a caller's
/// transaction, each to its value or, with `None`, cleared: a few
/// statements however many entities there are. A value already stored is
/// left untouched; answers how many stored values changed. The caller
/// serializes writers of these values.
pub async fn set_entity_values_in_transaction(
    tx: &mut sqlx::PgConnection,
    entity_type: EntityType,
    property_definition_id: Uuid,
    values: &[(String, Option<PropertyValue>)],
) -> Result<u64, PropertyQueryError> {
    let mut ids = Vec::new();
    let mut set = Vec::new();
    let mut stored = Vec::new();
    let mut cleared = Vec::new();
    let mut changed = 0;
    for (entity_id, value) in values {
        match value {
            Some(value) => {
                ids.push(macro_uuid::generate_uuid_v7());
                set.push(entity_id.clone());
                stored.push(serde_json::to_value(value)?);
            }
            None => cleared.push(entity_id.clone()),
        }
    }
    if !set.is_empty() {
        let facts =
            status_facts::status_facts(&mut *tx, property_definition_id, stored.iter().map(Some))
                .await?;
        let (groups, sources) = status_facts::columns(&facts);
        // Updating the cells already there first keeps the insert, and the
        // checks its triggers run per row, to the cells that are new.
        changed += sqlx::query!(
            r#"
            UPDATE entity_properties
            SET values = cell.value,
                status_option_group = cell.option_group,
                status_source_option_id = cell.source_option_id,
                updated_at = NOW()
            FROM UNNEST($1::text[], $2::jsonb[], $5::text[], $6::uuid[])
                AS cell(entity_id, value, option_group, source_option_id)
            WHERE entity_properties.entity_type = $3
              AND entity_properties.property_definition_id = $4
              AND entity_properties.entity_id = cell.entity_id
              AND entity_properties.values IS DISTINCT FROM cell.value
            "#,
            &set,
            &stored,
            entity_type as EntityType,
            property_definition_id,
            &groups as &[Option<String>],
            &sources as &[Option<Uuid>],
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        changed += sqlx::query!(
            r#"
            INSERT INTO entity_properties (
                id, entity_id, entity_type, property_definition_id, values,
                status_option_group, status_source_option_id
            )
            SELECT cell.id, cell.entity_id, $3, $4, cell.value, cell.option_group, cell.source_option_id
            FROM UNNEST($1::uuid[], $2::text[], $5::jsonb[], $6::text[], $7::uuid[])
                AS cell(id, entity_id, value, option_group, source_option_id)
            WHERE NOT EXISTS (
                SELECT 1 FROM entity_properties stored
                WHERE stored.entity_id = cell.entity_id
                  AND stored.entity_type = $3
                  AND stored.property_definition_id = $4
            )
            ON CONFLICT (entity_id, entity_type, property_definition_id)
            DO UPDATE SET
                values = EXCLUDED.values,
                status_option_group = EXCLUDED.status_option_group,
                status_source_option_id = EXCLUDED.status_source_option_id,
                updated_at = NOW()
            "#,
            &ids,
            &set,
            entity_type as EntityType,
            property_definition_id,
            &stored,
            &groups as &[Option<String>],
            &sources as &[Option<Uuid>],
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    if !cleared.is_empty() {
        changed += sqlx::query!(
            r#"
            DELETE FROM entity_properties
            WHERE entity_type = $1 AND property_definition_id = $2 AND entity_id = ANY($3)
            "#,
            entity_type as EntityType,
            property_definition_id,
            &cleared,
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    Ok(changed)
}

/// Upsert an entity property value (insert or update).
/// If the property doesn't exist, it will be created and attached to the entity.
/// If it exists, the value will be updated. The returned snapshot carries the
/// pre-write value captured after serializing concurrent writes, so consumers
/// can distinguish newly assigned agents from unchanged values.
pub async fn upsert_entity_property(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
    value: Option<PropertyValue>,
) -> Result<EntityPropertyMutationSnapshot, PropertyQueryError> {
    let mut tx = pool.begin().await?;
    let snapshot = upsert_entity_property_in_transaction(
        &mut tx,
        entity_id,
        entity_type,
        property_definition_id,
        value,
    )
    .await?;
    tx.commit().await?;
    Ok(snapshot)
}

/// [`upsert_entity_property`] inside a caller's transaction, so the write
/// commits or rolls back with the caller's other statements. The serializing
/// locks are held until that transaction ends.
pub async fn upsert_entity_property_in_transaction(
    tx: &mut sqlx::PgConnection,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
    value: Option<PropertyValue>,
) -> Result<EntityPropertyMutationSnapshot, PropertyQueryError> {
    if let Some(PropertyValue::SelectOption(options)) = &value {
        super::property_option_queries::hold_selected_options(tx, property_definition_id, options)
            .await?;
    }
    mutate_entity_property_in_transaction(
        tx,
        entity_id,
        entity_type,
        property_definition_id,
        |_| Ok(value),
    )
    .await
}

/// Attach a property to an entity with no value, only where the entity lacks
/// it: a value another writer stored first is kept. Answers whether a row was
/// added.
pub async fn attach_entity_property_if_absent(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
) -> Result<bool, PropertyQueryError> {
    let attached = sqlx::query!(
        r#"
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
        VALUES ($1, $2, $3, $4, NULL)
        ON CONFLICT (entity_id, entity_type, property_definition_id) DO NOTHING
        "#,
        macro_uuid::generate_uuid_v7(),
        entity_id,
        entity_type as EntityType,
        property_definition_id,
    )
    .execute(pool)
    .await?
    .rows_affected();
    Ok(attached > 0)
}

/// Add `agent` to an Assignees value unless it already holds an agent (a
/// `bot|` user), under the same locks as replacement writes, so a concurrent
/// assignment is neither overwritten nor joined by a second agent. `None` when
/// the value already holds an agent: nothing is written.
pub async fn add_agent_assignee_unless_assigned(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
    agent: EntityReference,
) -> anyhow::Result<Option<EntityPropertyMutationSnapshot>> {
    let mut tx = pool.begin().await?;
    let previous =
        lock_entity_property(&mut tx, entity_id, entity_type, property_definition_id).await?;
    let mut current = match decode_stored_property_value(previous)? {
        Some(PropertyValue::EntityRef(current)) => current,
        None => Vec::new(),
        Some(_) => return Err(InvalidStoredPropertyValue.into()),
    };
    let is_agent = |reference: &EntityReference| {
        reference.entity_type == EntityType::User
            && bot_id::BotIdStr::parse_from_str(&reference.entity_id).is_ok()
    };
    if current.iter().any(is_agent) {
        return Ok(None);
    }
    current.push(agent);
    let snapshot = write_locked_entity_property::<anyhow::Error>(
        &mut tx,
        entity_id,
        entity_type,
        property_definition_id,
        Some(PropertyValue::EntityRef(current)),
    )
    .await?;
    tx.commit().await?;
    Ok(Some(snapshot))
}

async fn mutate_entity_property_in_transaction<Error>(
    tx: &mut sqlx::PgConnection,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
    update: impl FnOnce(Option<serde_json::Value>) -> Result<Option<PropertyValue>, Error>,
) -> Result<EntityPropertyMutationSnapshot, Error>
where
    Error: From<sqlx::Error> + From<serde_json::Error>,
{
    let previous = lock_entity_property(tx, entity_id, entity_type, property_definition_id).await?;
    let value = update(previous)?;
    write_locked_entity_property(tx, entity_id, entity_type, property_definition_id, value).await
}

/// Take the locks every writer of one entity property serializes on, and
/// read its stored value under them. Held until the transaction ends.
async fn lock_entity_property(
    tx: &mut sqlx::PgConnection,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
) -> Result<Option<serde_json::Value>, sqlx::Error> {
    // Serialize first assignments even when no row exists to lock yet. Keep
    // this separate from the UPSERT so its statement snapshot starts after
    // the preceding writer commits, rather than before waiting for that row.
    sqlx::query!(
        r#"SELECT pg_advisory_xact_lock(hashtextextended($1, 0))"#,
        format!("entity_property:{entity_type}:{entity_id}:{property_definition_id}"),
    )
    .execute(&mut *tx)
    .await?;

    // Other property operations use row locks rather than this advisory lock.
    // Wait for those writers too before the UPSERT captures its previous value.
    let previous = sqlx::query_scalar!(
        r#"
            SELECT values as "values: serde_json::Value"
            FROM entity_properties
            WHERE entity_id = $1 AND entity_type = $2 AND property_definition_id = $3
            FOR UPDATE
            "#,
        entity_id,
        entity_type as EntityType,
        property_definition_id,
    )
    .fetch_optional(&mut *tx)
    .await?;
    Ok(previous.flatten())
}

/// Store `value` once [`lock_entity_property`] holds the locks, returning it
/// with the value it replaced.
async fn write_locked_entity_property<Error>(
    tx: &mut sqlx::PgConnection,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
    value: Option<PropertyValue>,
) -> Result<EntityPropertyMutationSnapshot, Error>
where
    Error: From<sqlx::Error> + From<serde_json::Error>,
{
    let id = macro_uuid::generate_uuid_v7();

    // Serialize PropertyValue to JSONB (or NULL if None)
    let value_json = match value {
        Some(v) => serde_json::to_value(&v)?,
        None => serde_json::Value::Null,
    };

    // The value is never logged: a user reference carries an email.
    tracing::debug!(
        %property_definition_id,
        has_value = !value_json.is_null(),
        "upserting entity property"
    );

    let facts =
        status_facts::status_facts_of(&mut *tx, property_definition_id, Some(&value_json)).await?;

    // The locks above make this fresh statement snapshot authoritative.
    let row = sqlx::query_as!(
        EntityPropertyMutationRow,
        r#"
        WITH previous AS (
            SELECT values FROM entity_properties
            WHERE entity_id = $2 AND entity_type = $3 AND property_definition_id = $4
        )
        INSERT INTO entity_properties (
            id, entity_id, entity_type, property_definition_id, values,
            status_option_group, status_source_option_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (entity_id, entity_type, property_definition_id)
        DO UPDATE SET
            values = EXCLUDED.values,
            status_option_group = EXCLUDED.status_option_group,
            status_source_option_id = EXCLUDED.status_source_option_id,
            updated_at = NOW()
        RETURNING
            id,
            entity_id,
            entity_type as "entity_type: EntityType",
            property_definition_id,
            values as "value: serde_json::Value",
            (SELECT values FROM previous) as "previous: serde_json::Value",
            created_at,
            updated_at
        "#,
        id,
        entity_id,
        entity_type as EntityType,
        property_definition_id,
        value_json,
        facts.group,
        facts.source_option_id,
    )
    .fetch_one(&mut *tx)
    .await?;

    tracing::debug!("successfully upserted entity property");

    Ok(row.into_snapshot()?)
}

/// Atomically add one option to a multi-select entity property value, creating
/// the row if the property is not yet attached. Re-adding a present option is a
/// no-op (deduped). The whole change is one row-locked statement applied to the
/// current stored value, so concurrent adds merge instead of one overwriting
/// the other (no read-modify-write lost update). A NULL or non-SelectOption
/// existing value is coerced to a single-element SelectOption.
pub async fn add_entity_property_option(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
    option_id: Uuid,
) -> anyhow::Result<EntityPropertyMutationSnapshot> {
    let mut tx = pool.begin().await?;
    super::property_option_queries::hold_selected_options(
        &mut tx,
        property_definition_id,
        &[option_id],
    )
    .await?;
    if property_definition_id == SystemPropertyKey::STATUS_UUID {
        let snapshot = mutate_entity_property_in_transaction::<anyhow::Error>(
            &mut tx,
            entity_id,
            entity_type,
            property_definition_id,
            // Status is single-select: adding an option selects it.
            |_| Ok(Some(PropertyValue::SelectOption(vec![option_id]))),
        )
        .await?;
        tx.commit().await?;
        return Ok(snapshot);
    }
    let id = macro_uuid::generate_uuid_v7();

    let row = sqlx::query_as!(
        EntityPropertyMutationRow,
        r#"
        WITH previous AS (
            SELECT values FROM entity_properties
            WHERE entity_id = $2 AND entity_type = $3 AND property_definition_id = $4
        )
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
        VALUES (
            $1, $2, $3, $4,
            jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($5::text))
        )
        ON CONFLICT (entity_id, entity_type, property_definition_id)
        DO UPDATE SET
            values = CASE
                WHEN entity_properties.values ->> 'type' = 'SelectOption'
                     AND entity_properties.values -> 'value' @> jsonb_build_array($5::text)
                    THEN entity_properties.values
                WHEN entity_properties.values ->> 'type' = 'SelectOption'
                    THEN jsonb_set(
                            entity_properties.values,
                            '{value}',
                            (entity_properties.values -> 'value') || jsonb_build_array($5::text)
                        )
                ELSE jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($5::text))
            END,
            updated_at = NOW()
        RETURNING
            id,
            entity_id,
            entity_type as "entity_type: EntityType",
            property_definition_id,
            values as "value: serde_json::Value",
            (SELECT values FROM previous) as "previous: serde_json::Value",
            created_at,
            updated_at
        "#,
        id,
        entity_id,
        entity_type as EntityType,
        property_definition_id,
        option_id.to_string(),
    )
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(row.into_snapshot()?)
}

/// Atomically remove one option from a multi-select entity property value. A
/// no-op if the property is unattached or the option is not present. One
/// row-locked statement applied to the current stored value, so it composes
/// with concurrent adds/removes without a lost update.
pub async fn remove_entity_property_option(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    property_definition_id: Uuid,
    option_id: Uuid,
) -> anyhow::Result<Option<EntityPropertyMutationSnapshot>> {
    if property_definition_id == SystemPropertyKey::STATUS_UUID {
        let mut tx = pool.begin().await?;
        let current =
            lock_entity_property(&mut tx, entity_id, entity_type, property_definition_id).await?;
        let Some(mut selected) = stored_select_options(current.as_ref()) else {
            return Ok(None);
        };
        if !selected.contains(&option_id) {
            return Ok(None);
        }
        selected.retain(|selected| *selected != option_id);
        let snapshot = write_locked_entity_property::<anyhow::Error>(
            &mut tx,
            entity_id,
            entity_type,
            property_definition_id,
            Some(PropertyValue::SelectOption(selected)),
        )
        .await?;
        tx.commit().await?;
        return Ok(Some(snapshot));
    }
    let row = sqlx::query_as!(
        EntityPropertyMutationRow,
        r#"
        WITH previous AS (
            SELECT values FROM entity_properties
            WHERE entity_id = $1 AND entity_type = $2 AND property_definition_id = $3
        )
        UPDATE entity_properties
        SET values = jsonb_set(
                values,
                '{value}',
                COALESCE(
                    (
                        SELECT jsonb_agg(elem)
                        FROM jsonb_array_elements(values -> 'value') AS elem
                        WHERE elem <> to_jsonb($4::text)
                    ),
                    '[]'::jsonb
                )
            ),
            updated_at = NOW()
        WHERE entity_id = $1
          AND entity_type = $2
          AND property_definition_id = $3
          AND values ->> 'type' = 'SelectOption'
          AND values -> 'value' @> jsonb_build_array($4::text)
        RETURNING
            id,
            entity_id,
            entity_type as "entity_type: EntityType",
            property_definition_id,
            values as "value: serde_json::Value",
            (SELECT values FROM previous) as "previous: serde_json::Value",
            created_at,
            updated_at
        "#,
        entity_id,
        entity_type as EntityType,
        property_definition_id,
        option_id.to_string(),
    )
    .fetch_optional(pool)
    .await?;

    Ok(row
        .map(EntityPropertyMutationRow::into_snapshot)
        .transpose()?)
}

/// Apply option deltas to several of an entity's multi-select property values in
/// one transaction, returning each property's final option ids.
///
/// A property is only attached (row created) when there are options to add;
/// otherwise the row is locked with `SELECT ... FOR UPDATE` before its current
/// value is read, diffed, and rewritten. A removal-only update on an unattached
/// property is a no-op — it does not create an empty row. Because each delta is
/// applied to the freshly locked value, two bulk updates racing on the same row
/// compose instead of overwriting each other (no lost update). The whole batch
/// shares one transaction, so a failure on any property rolls back the batch.
pub async fn bulk_update_entity_property_options(
    pool: &Pool<Postgres>,
    entity_id: &str,
    entity_type: EntityType,
    updates: &[EntityPropertyOptionUpdate],
) -> anyhow::Result<Vec<EntityPropertyOptionSelection>> {
    let mut tx = pool.begin().await?;
    let mut selections = Vec::with_capacity(updates.len());

    // Acquire row locks in a consistent order across all callers so two bulk
    // updates touching the same properties in different orders can't deadlock.
    let mut ordered: Vec<&EntityPropertyOptionUpdate> = updates.iter().collect();
    ordered.sort_by_key(|update| update.property_definition_id);

    for update in ordered {
        super::property_option_queries::hold_selected_options(
            &mut tx,
            update.property_definition_id,
            &update.add_option_ids,
        )
        .await?;
        let has_additions = !update.add_option_ids.is_empty();

        // Attach the property only when adding options. A concurrent creator
        // blocks on the unique index here until it commits, after which this
        // insert is a no-op and the FOR UPDATE below sequences the two writers.
        if has_additions {
            let id = macro_uuid::generate_uuid_v7();
            sqlx::query!(
                r#"
                INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
                VALUES (
                    $1, $2, $3, $4,
                    jsonb_build_object('type', 'SelectOption', 'value', '[]'::jsonb)
                )
                ON CONFLICT (entity_id, entity_type, property_definition_id) DO NOTHING
                "#,
                id,
                entity_id,
                entity_type as EntityType,
                update.property_definition_id,
            )
            .execute(&mut *tx)
            .await?;
        }

        // Lock the row (if any) and read the current stored value before diffing.
        let existing = sqlx::query_scalar!(
            r#"
            SELECT values as "values: serde_json::Value"
            FROM entity_properties
            WHERE entity_id = $1 AND entity_type = $2 AND property_definition_id = $3
            FOR UPDATE
            "#,
            entity_id,
            entity_type as EntityType,
            update.property_definition_id,
        )
        .fetch_optional(&mut *tx)
        .await?;

        let row_exists = existing.is_some();
        // The locked pre-write value doubles as the activity transition's
        // "from" side.
        let previous_value: Option<PropertyValue> = existing
            .flatten()
            .and_then(|value| serde_json::from_value(value).ok());
        let current_ids = match &previous_value {
            Some(PropertyValue::SelectOption(ids)) => ids.clone(),
            _ => Vec::new(),
        };

        let final_ids = apply_option_delta(
            current_ids,
            &update.add_option_ids,
            &update.remove_option_ids,
        );

        // Nothing to add and no row to remove from: a no-op, leave the DB alone.
        let mutation = if row_exists {
            let value_json = serde_json::json!({
                "type": "SelectOption",
                "value": final_ids,
            });
            let facts = status_facts::status_facts_of(
                &mut *tx,
                update.property_definition_id,
                Some(&value_json),
            )
            .await?;
            let row = sqlx::query_as!(
                EntityPropertyMutationRow,
                r#"
                UPDATE entity_properties
                SET values = $4,
                    status_option_group = $5,
                    status_source_option_id = $6,
                    updated_at = NOW()
                WHERE entity_id = $1 AND entity_type = $2 AND property_definition_id = $3
                RETURNING
                    id,
                    entity_id,
                    entity_type as "entity_type: EntityType",
                    property_definition_id,
                    values as "value: serde_json::Value",
                    NULL as "previous: serde_json::Value",
                    created_at,
                    updated_at
                "#,
                entity_id,
                entity_type as EntityType,
                update.property_definition_id,
                value_json,
                facts.group,
                facts.source_option_id,
            )
            .fetch_one(&mut *tx)
            .await?;
            // The FOR UPDATE read above is the authoritative pre-write value;
            // the query returns a NULL placeholder for it.
            let mut snapshot = row.into_snapshot()?;
            snapshot.previous_value = previous_value;
            Some(snapshot)
        } else {
            None
        };

        selections.push(EntityPropertyOptionSelection::from_persistence(
            update.property_definition_id,
            final_ids,
            mutation,
        ));
    }

    tx.commit().await?;
    Ok(selections)
}

/// The option ids of a stored select value; `None` for any other value.
/// Status option edits are made in Rust, so the write stores the result's
/// facts ([`status_facts`]); other definitions edit in SQL.
fn stored_select_options(value: Option<&serde_json::Value>) -> Option<Vec<Uuid>> {
    let value = value?;
    if value.get("type")?.as_str()? != "SelectOption" {
        return None;
    }
    Some(
        value
            .get("value")?
            .as_array()?
            .iter()
            .filter_map(|id| id.as_str()?.parse().ok())
            .collect(),
    )
}

/// Apply an add/remove delta to a stored option-id list, keeping the order of
/// surviving options and appending new ones. An id named in both add and remove
/// is removed (removals win), matching a delta where the two sets are disjoint.
fn apply_option_delta(current: Vec<Uuid>, add: &[Uuid], remove: &[Uuid]) -> Vec<Uuid> {
    let remove_set: std::collections::HashSet<Uuid> = remove.iter().copied().collect();
    let mut result: Vec<Uuid> = current
        .into_iter()
        .filter(|id| !remove_set.contains(id))
        .collect();
    for id in add {
        if !remove_set.contains(id) && !result.contains(id) {
            result.push(*id);
        }
    }
    result
}

/// Counts how many of the provided option IDs exist for the property definition.
#[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
pub async fn count_valid_property_options(
    pool: &Pool<Postgres>,
    property_definition_id: Uuid,
    option_ids: &[Uuid],
) -> anyhow::Result<i64> {
    let count: (i64,) = sqlx::query_as(
        r#"
        SELECT COUNT(*)
        FROM property_options
        WHERE property_definition_id = $1
        AND id = ANY($2)
        "#,
    )
    .bind(property_definition_id)
    .bind(option_ids)
    .fetch_one(pool)
    .await?;

    Ok(count.0)
}

/// Deletes an entity property by its ID.
#[tracing::instrument(skip(pool))]
pub async fn delete_entity_property(
    pool: &Pool<Postgres>,
    entity_property_id: Uuid,
) -> anyhow::Result<()> {
    sqlx::query!(
        "DELETE FROM entity_properties WHERE id = $1",
        entity_property_id
    )
    .execute(pool)
    .await?;

    Ok(())
}

/// Delete assignments and capture surviving dependency endpoints before cascades
/// erase the edges needed to identify them. Return receipts only after commit.
#[tracing::instrument(skip_all, fields(entity_id = tracing::field::Empty, entity_type = ?entity_reference.entity_type), err)]
pub async fn delete_entity_properties(
    pool: &Pool<Postgres>,
    entity_reference: &EntityReference,
) -> anyhow::Result<Vec<EntityPropertyMutationSnapshot>> {
    // Canonical documents use both legacy DOCUMENT and task-specific storage.
    // The document subtype can already be gone when a cleanup job is redelivered.
    let document_namespaces = matches!(
        entity_reference.entity_type,
        EntityType::Document | EntityType::Task
    );
    let entity_id = Uuid::parse_str(&entity_reference.entity_id).ok();
    if let Some(entity_id) = entity_id {
        tracing::Span::current().record("entity_id", tracing::field::display(entity_id));
    }
    let task_id = entity_id.filter(|_| document_namespaces);
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '10s'")
        .execute(&mut *tx)
        .await?;
    if let Some(task_id) = task_id {
        let discovered = super::task_dependency_queries::neighbors(&mut tx, task_id).await?;
        super::task_dependency_queries::lock_cleanup_endpoints(&mut tx, task_id, &discovered)
            .await?;
    }
    let before = sqlx::query!(
        r#"SELECT target.id AS "id!", target.values FROM (
            SELECT blocking_property_id AS id FROM task_dependency_edges WHERE dependent_task_id = $1
            UNION
            SELECT dependent_property_id AS id FROM task_dependency_edges WHERE blocker_task_id = $1
        ) reciprocal
        CROSS JOIN LATERAL (SELECT id, entity_id, values FROM entity_properties
            WHERE id = reciprocal.id LIMIT 1) target
        WHERE target.entity_id <> $2"#,
        task_id,
        entity_reference.entity_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM entity_properties WHERE entity_id = $1 AND (entity_type = $2 OR ($3 AND entity_type IN ('DOCUMENT', 'TASK')))",
        entity_reference.entity_id,
        entity_reference.entity_type as _,
        document_namespaces,
    )
    .execute(&mut *tx)
    .await?;
    let ids = before.iter().map(|row| row.id).collect::<Vec<_>>();
    let after = sqlx::query!(
        r#"SELECT id, entity_id, entity_type AS "entity_type: EntityType",
            property_definition_id, created_at, updated_at, values
            FROM entity_properties WHERE id = ANY($1)"#,
        &ids
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut previous = before
        .into_iter()
        .map(|row| (row.id, row.values))
        .collect::<std::collections::HashMap<_, _>>();
    let mut reciprocal = Vec::with_capacity(after.len());
    for row in after {
        reciprocal.push(EntityPropertyMutationSnapshot {
            property: EntityProperty {
                id: row.id,
                entity_id: row.entity_id,
                entity_type: row.entity_type,
                property_definition_id: row.property_definition_id,
                created_at: row.created_at,
                updated_at: row.updated_at,
            },
            value: decode_stored_property_value(row.values)?,
            // Previous metadata must not prevent cleanup from repairing legacy data.
            previous_value: decode_stored_property_value(previous.remove(&row.id).flatten())
                .ok()
                .flatten(),
        });
    }
    tx.commit().await?;
    Ok(reciprocal)
}
