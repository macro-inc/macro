//! Query for foreign entity access.

use sqlx::PgPool;
use std::collections::HashSet;
use uuid::Uuid;

#[cfg(test)]
mod test;

#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;

/// Check whether any stored-for source pair grants access to a foreign entity.
#[tracing::instrument(err, skip(pool, source_ids, source_auth_entities))]
pub async fn has_foreign_entity_access(
    pool: &PgPool,
    foreign_entity_id: &Uuid,
    source_ids: &[String],
    source_auth_entities: &[String],
) -> Result<bool, sqlx::Error> {
    if source_ids.is_empty()
        || source_auth_entities.is_empty()
        || source_ids.len() != source_auth_entities.len()
    {
        return Ok(false);
    }

    sqlx::query_scalar!(
        r#"
        WITH source_pairs AS (
            SELECT DISTINCT stored_for_id, stored_for_auth_entity
            FROM UNNEST($2::text[], $3::text[])
                AS source_rows(stored_for_id, stored_for_auth_entity)
        )
        SELECT EXISTS (
            SELECT 1
            FROM foreign_entity fe
            WHERE fe.id = $1
              AND EXISTS (
                SELECT 1
                FROM source_pairs s
                WHERE s.stored_for_id = fe.stored_for_id
                  AND s.stored_for_auth_entity = fe.stored_for_auth_entity
              )
        ) AS "has_access!"
        "#,
        foreign_entity_id,
        source_ids,
        source_auth_entities,
    )
    .fetch_one(pool)
    .await
}

/// Foreign entities one statement asks about at most.
const FOREIGN_ENTITY_ACCESS_BATCH: usize = 500;

/// [`has_foreign_entity_access`] for many foreign entities: the ones any
/// stored-for source pair grants. One statement per
/// [`FOREIGN_ENTITY_ACCESS_BATCH`] entities instead of one per entity.
#[tracing::instrument(err, skip_all, fields(foreign_entity_count = foreign_entity_ids.len()))]
pub async fn foreign_entities_with_access(
    pool: &PgPool,
    foreign_entity_ids: &[Uuid],
    source_ids: &[String],
    source_auth_entities: &[String],
) -> Result<HashSet<Uuid>, sqlx::Error> {
    let mut granted = HashSet::new();
    if source_ids.is_empty()
        || source_auth_entities.is_empty()
        || source_ids.len() != source_auth_entities.len()
    {
        return Ok(granted);
    }

    for batch in foreign_entity_ids.chunks(FOREIGN_ENTITY_ACCESS_BATCH) {
        let ids = sqlx::query_scalar!(
            r#"
            WITH source_pairs AS (
                SELECT DISTINCT stored_for_id, stored_for_auth_entity
                FROM UNNEST($2::text[], $3::text[])
                    AS source_rows(stored_for_id, stored_for_auth_entity)
            )
            SELECT fe.id AS "id!"
            FROM foreign_entity fe
            WHERE fe.id = ANY($1)
              AND EXISTS (
                SELECT 1
                FROM source_pairs s
                WHERE s.stored_for_id = fe.stored_for_id
                  AND s.stored_for_auth_entity = fe.stored_for_auth_entity
              )
            "#,
            batch,
            source_ids,
            source_auth_entities,
        )
        .fetch_all(pool)
        .await?;
        granted.extend(ids);
    }
    Ok(granted)
}

#[cfg(feature = "explain_binary")]
#[tracing::instrument(err, skip(pool, source_ids, source_auth_entities))]
pub async fn list_foreign_entity_grants(
    pool: &PgPool,
    foreign_entity_id: &Uuid,
    source_ids: &[String],
    source_auth_entities: &[String],
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    if source_ids.is_empty()
        || source_auth_entities.is_empty()
        || source_ids.len() != source_auth_entities.len()
    {
        return Ok(vec![]);
    }

    let rows = sqlx::query!(
        r#"
        WITH source_pairs AS (
            SELECT DISTINCT stored_for_id, stored_for_auth_entity
            FROM UNNEST($2::text[], $3::text[])
                AS source_rows(stored_for_id, stored_for_auth_entity)
        )
        SELECT
            fe.stored_for_id AS "stored_for_id!",
            fe.stored_for_auth_entity AS "stored_for_auth_entity!"
        FROM foreign_entity fe
        JOIN source_pairs s
          ON s.stored_for_id = fe.stored_for_id
         AND s.stored_for_auth_entity = fe.stored_for_auth_entity
        WHERE fe.id = $1
        "#,
        foreign_entity_id,
        source_ids,
        source_auth_entities,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            AccessGrant::foreign_entity_auth(&row.stored_for_auth_entity).map(
                |stored_for_auth_entity| AccessGrant::ForeignEntity {
                    stored_for_id: row.stored_for_id,
                    stored_for_auth_entity,
                },
            )
        })
        .collect())
}

/// Current personal owner or team members of a foreign record.
#[tracing::instrument(err, skip(pool))]
pub async fn get_foreign_entity_users(
    pool: &PgPool,
    foreign_entity_id: &Uuid,
) -> anyhow::Result<Vec<macro_user_id::user_id::MacroUserIdStr<'static>>> {
    use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
    let users = sqlx::query_scalar!(
        r#"
        SELECT stored_for_id AS "user_id!" FROM foreign_entity
        WHERE id = $1 AND stored_for_auth_entity = 'user'
        UNION
        SELECT tu.user_id AS "user_id!"
        FROM foreign_entity fe
        JOIN team_user tu ON tu.team_id = CASE
            WHEN fe.stored_for_auth_entity = 'team' THEN fe.stored_for_id::uuid END
        WHERE fe.id = $1 AND fe.stored_for_auth_entity = 'team'
        "#,
        foreign_entity_id,
    )
    .fetch_all(pool)
    .await?;
    users
        .into_iter()
        .map(|user| {
            MacroUserIdStr::parse_from_str(&user)
                .map(|id| id.into_owned())
                .map_err(anyhow::Error::from)
        })
        .collect()
}
