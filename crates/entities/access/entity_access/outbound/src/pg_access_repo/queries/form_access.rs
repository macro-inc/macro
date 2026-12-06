//! Query for form access level.

use crate::pg_access_repo::queries::SourceIds;
#[cfg(feature = "explain_binary")]
use crate::pg_access_repo::queries::list_entity_access_grants;
use crate::sql_types::AccessLevel;
#[cfg(feature = "explain_binary")]
use entity_access_core::models::AccessGrant;
use entity_access_core::models::AccessLevel as DomainAccessLevel;
#[cfg(feature = "explain_binary")]
use entity_kind::EntityType;
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// The highest access level `source_ids` hold on a form: its `entity_access`
/// grants, plus View for anyone while the form's audience is public and it is
/// not trashed. With no source ids (an anonymous caller) only the public arm
/// can answer, and it never answers more than View.
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn get_form_access(
    pool: &PgPool,
    form_id: &Uuid,
    source_ids: &SourceIds,
) -> Result<Option<DomainAccessLevel>, sqlx::Error> {
    let all_level_strings: Vec<Option<String>> = sqlx::query_scalar!(
        r#"
        SELECT access_level::text
        FROM entity_access
        WHERE entity_id = $1
        AND entity_type = 'form'
        AND source_id = ANY($2)

        UNION ALL

        SELECT 'view'
        FROM forms
        WHERE id = $1
        AND audience = 'public'
        AND trashed_at IS NULL
        "#,
        form_id,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    super::database_access::highest_access_level(&all_level_strings)
}

/// The grants `source_ids` hold on each of `form_ids`, in one read. Forms
/// without a grant are left out, even public ones: [`get_form_access`]
/// answers those, and a grant is never below the public arm's View.
#[tracing::instrument(err, skip_all, fields(form_count = form_ids.len()))]
pub async fn get_forms_access(
    pool: &PgPool,
    form_ids: &[Uuid],
    source_ids: &SourceIds,
) -> Result<HashMap<Uuid, DomainAccessLevel>, sqlx::Error> {
    let mut highest: HashMap<Uuid, DomainAccessLevel> = HashMap::new();
    if form_ids.is_empty() || source_ids.0.is_empty() {
        return Ok(highest);
    }
    let rows = sqlx::query!(
        r#"
        SELECT ea.entity_id AS "id!", ea.access_level AS "access_level!: AccessLevel"
        FROM entity_access ea
        WHERE ea.entity_id = ANY($1)
        AND ea.entity_type = 'form'
        AND ea.source_id = ANY($2)
        "#,
        form_ids,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;
    for row in rows {
        let access_level = DomainAccessLevel::from(row.access_level);
        highest
            .entry(row.id)
            .and_modify(|level| *level = (*level).max(access_level))
            .or_insert(access_level);
    }
    Ok(highest)
}

/// The highest access level `source_ids` hold through grants on every live
/// form they reach, ordered by form id. The public arm is deliberately absent:
/// a public audience makes a form answerable by link, not listed to everyone.
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn list_form_access(
    pool: &PgPool,
    source_ids: &SourceIds,
) -> Result<Vec<(Uuid, DomainAccessLevel)>, sqlx::Error> {
    if source_ids.0.is_empty() {
        return Ok(Vec::new());
    }

    let rows = sqlx::query!(
        r#"
        SELECT ea.entity_id, ea.access_level AS "access_level: AccessLevel"
        FROM entity_access ea
        JOIN forms f ON f.id = ea.entity_id
        WHERE ea.entity_type = 'form'
        AND ea.source_id = ANY($1)
        AND f.trashed_at IS NULL
        "#,
        &source_ids.0,
    )
    .fetch_all(pool)
    .await?;

    let mut highest: BTreeMap<Uuid, DomainAccessLevel> = BTreeMap::new();
    for row in rows {
        let access_level: DomainAccessLevel = row.access_level.into();
        highest
            .entry(row.entity_id)
            .and_modify(|level| *level = (*level).max(access_level))
            .or_insert(access_level);
    }
    Ok(highest.into_iter().collect())
}

/// List the grants behind a form's access: its `entity_access` rows, and the
/// public audience when it applies.
#[cfg(feature = "explain_binary")]
#[tracing::instrument(err, skip(pool, source_ids))]
pub async fn explain_form_access(
    pool: &PgPool,
    form_id: &Uuid,
    source_ids: &SourceIds,
) -> Result<Vec<AccessGrant>, sqlx::Error> {
    let mut grants = list_entity_access_grants(pool, form_id, EntityType::Form, source_ids).await?;
    let is_public = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM forms
            WHERE id = $1
            AND audience = 'public'
            AND trashed_at IS NULL
        ) AS "is_public!"
        "#,
        form_id,
    )
    .fetch_one(pool)
    .await?;
    if is_public {
        grants.push(AccessGrant::PublicForm);
    }
    Ok(grants)
}
