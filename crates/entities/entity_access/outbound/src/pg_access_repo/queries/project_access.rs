//! Query for project access level.

use crate::sql_types::AccessLevel;
#[cfg(test)]
mod test;

use crate::pg_access_repo::queries::SourceIds;
#[cfg(feature = "explain_binary")]
use crate::pg_access_repo::queries::list_entity_access_grants;
#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;
use entity_access_core::models::AccessLevel as DomainAccessLevel;
#[cfg(feature = "explain_binary")]
use entity_kind::EntityType;
use sqlx::PgPool;
use std::str::FromStr;

/// Get the highest access level a user has for a project.
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn get_project_access(
    pool: &PgPool,
    project_id: &uuid::Uuid,
    source_ids: &SourceIds,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    // Check share permission access only
    if source_ids.0.is_empty() {
        let access_level = sqlx::query_scalar!(
            r#"
            SELECT
                sp."linkShareAccessLevel" AS "access_level!: AccessLevel"
            FROM "SharePermission" sp
            WHERE sp."linkShare" = 'PUBLIC'
            AND sp."linkShareAccessLevel" IS NOT NULL
            AND sp.id IN (
                SELECT "sharePermissionId" FROM "ProjectPermission" WHERE "projectId" = $1
            )

            "#,
            &project_id.to_string()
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
            AND entity_type = 'project'
            AND source_id = ANY($2)

            UNION ALL
            -- Source 2: project link share permission
            SELECT
                sp."linkShareAccessLevel"::text AS access_level
            FROM "SharePermission" sp
            WHERE sp."linkShareAccessLevel" IS NOT NULL
            AND sp.id IN (
                SELECT "sharePermissionId" FROM "ProjectPermission" WHERE "projectId" = $3
            )
            AND (
                sp."linkShare" = 'PUBLIC'
                OR (
                    sp."linkShare" = 'TEAM'
                    AND EXISTS (
                        SELECT 1
                        FROM "Project" p
                        CROSS JOIN owner_team(p."userId") owner_team
                        WHERE p.id = $3
                        AND owner_team.team_id::text = ANY($2)
                    )
                )
            )
        ) AS combined_access
        "#,
        project_id,
        &source_ids.0,
        &project_id.to_string()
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
pub async fn explain_project_access(
    pool: &PgPool,
    project_id: &uuid::Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let mut grants =
        list_entity_access_grants(pool, project_id, EntityType::Project, source_ids).await?;
    let project_id_str = project_id.to_string();

    let public_levels = sqlx::query_scalar!(
        r#"
        SELECT
            sp."linkShareAccessLevel" AS "access_level!: AccessLevel"
        FROM "SharePermission" sp
        WHERE sp."linkShare" = 'PUBLIC'
          AND sp."linkShareAccessLevel" IS NOT NULL
          AND sp.id IN (
              SELECT "sharePermissionId" FROM "ProjectPermission" WHERE "projectId" = $1
          )
        "#,
        &project_id_str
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
            sp."linkShareAccessLevel" AS "access_level!: AccessLevel",
            owner_team.team_id AS "owner_team_id!"
        FROM "SharePermission" sp
        JOIN "ProjectPermission" pp ON pp."sharePermissionId" = sp.id
        JOIN "Project" p ON p.id = pp."projectId"
        JOIN owner_team(p."userId") owner_team
          ON owner_team.team_id::text = ANY($2)
        WHERE pp."projectId" = $1
          AND sp."linkShare" = 'TEAM'
          AND sp."linkShareAccessLevel" IS NOT NULL
        "#,
        &project_id_str,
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
