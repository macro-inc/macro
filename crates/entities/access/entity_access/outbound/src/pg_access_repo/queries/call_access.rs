//! Query for call access level.

use crate::sql_types::AccessLevel;
#[cfg(test)]
mod test;

#[cfg(feature = "explain_binary")]
use crate::pg_access_repo::queries::list_entity_access_grants;
use crate::pg_access_repo::queries::{PublicLinks, SourceIds};
#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;
use entity_access_core::models::AccessLevel as DomainAccessLevel;
#[cfg(feature = "explain_binary")]
use entity_kind::EntityType;
use sqlx::PgPool;
use std::str::FromStr;

/// Get the highest access level a user has for a call.
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn get_call_access(
    pool: &PgPool,
    call_id: &uuid::Uuid,
    source_ids: &SourceIds,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    call_access(pool, call_id, source_ids, PublicLinks::Grant).await
}

/// The highest level a signed-in user holds on a call through a relationship
/// with it, as [`get_call_access`] decides it with anyone-with-the-link
/// shares left out.
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn get_call_relationship_access(
    pool: &PgPool,
    call_id: &uuid::Uuid,
    source_ids: &SourceIds,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    call_access(pool, call_id, source_ids, PublicLinks::Ignore).await
}

async fn call_access(
    pool: &PgPool,
    call_id: &uuid::Uuid,
    source_ids: &SourceIds,
    public_links: PublicLinks,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    // Check share permission access only
    if source_ids.0.is_empty() {
        if public_links == PublicLinks::Ignore {
            return Ok(None);
        }
        let access_level = sqlx::query_scalar!(
            r#"
            SELECT
                share_permission."linkShareAccessLevel" AS "access_level!: AccessLevel"
            FROM "SharePermission" share_permission
            JOIN (
                SELECT share_permission_id FROM call_entities WHERE id = $1
            ) call_item ON call_item.share_permission_id = share_permission.id
            WHERE share_permission."linkShare" = 'PUBLIC'
              AND share_permission."linkShareAccessLevel" IS NOT NULL
            "#,
            call_id,
        )
        .fetch_optional(pool)
        .await
        .map(|value| value.map(DomainAccessLevel::from))?;

        return Ok(access_level);
    }

    let all_level_strings: Vec<Option<String>> = sqlx::query_scalar!(
        r#"
        SELECT access_level FROM (
            -- Source 1: entity_access source_id match
            SELECT
                access_level::text FROM entity_access
            WHERE entity_id = $1
            AND entity_type = 'call'
            AND source_id = ANY($2)

            UNION ALL
            -- Source 2: call link share permission
            SELECT
                share_permission."linkShareAccessLevel"::text AS access_level
            FROM "SharePermission" share_permission
            JOIN (
                SELECT share_permission_id, user_id AS created_by FROM call_entities WHERE id = $1
            ) call_item ON call_item.share_permission_id = share_permission.id
            WHERE share_permission."linkShareAccessLevel" IS NOT NULL
              AND (
                  (share_permission."linkShare" = 'PUBLIC' AND $3::boolean)
                  OR (
                      share_permission."linkShare" = 'TEAM'
                      AND EXISTS (
                          SELECT 1
                          FROM team_user owner_team
                          WHERE owner_team.user_id = call_item.created_by
                            AND owner_team.team_id::text = ANY($2)
                      )
                  )
              )
        ) AS combined_access
        "#,
        call_id,
        &source_ids.0,
        public_links.grants(),
    )
    .fetch_all(pool)
    .await?;

    let highest_level = all_level_strings
        .iter()
        .filter_map(|opt| {
            opt.as_ref()
                .and_then(|s| DomainAccessLevel::from_str(s).ok())
        })
        .max();

    Ok(highest_level)
}

#[cfg(feature = "explain_binary")]
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn explain_call_access(
    pool: &PgPool,
    call_id: &uuid::Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let mut grants = list_entity_access_grants(pool, call_id, EntityType::Call, source_ids).await?;

    let public_levels = sqlx::query_scalar!(
        r#"
        SELECT
            share_permission."linkShareAccessLevel" AS "access_level!: AccessLevel"
        FROM "SharePermission" share_permission
        JOIN (
            SELECT share_permission_id FROM call_entities WHERE id = $1
        ) call_item ON call_item.share_permission_id = share_permission.id
        WHERE share_permission."linkShare" = 'PUBLIC'
          AND share_permission."linkShareAccessLevel" IS NOT NULL
        "#,
        call_id,
    )
    .fetch_all(pool)
    .await
    .map(|value| {
        value
            .into_iter()
            .map(DomainAccessLevel::from)
            .collect::<Vec<_>>()
    })?;
    grants.extend(
        public_levels
            .into_iter()
            .map(|access_level| AccessGrant::PublicLink { access_level }),
    );

    if source_ids.0.is_empty() {
        return Ok(grants);
    }

    let team_rows = sqlx::query!(
        r#"
        SELECT
            share_permission."linkShareAccessLevel" AS "access_level!: AccessLevel",
            owner_team.team_id AS "owner_team_id!"
        FROM "SharePermission" share_permission
        JOIN (
            SELECT share_permission_id, user_id AS created_by FROM call_entities WHERE id = $1
        ) call_item ON call_item.share_permission_id = share_permission.id
        JOIN team_user owner_team
          ON owner_team.user_id = call_item.created_by
         AND owner_team.team_id::text = ANY($2)
        WHERE share_permission."linkShare" = 'TEAM'
          AND share_permission."linkShareAccessLevel" IS NOT NULL
        "#,
        call_id,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;
    grants.extend(team_rows.into_iter().map(|row| AccessGrant::TeamLink {
        access_level: row.access_level.into(),
        owner_team_id: row.owner_team_id,
    }));

    Ok(grants)
}
