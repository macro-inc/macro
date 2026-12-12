//! Query for CRM contact access level.

use crate::sql_types::AccessLevel;
#[cfg(test)]
mod test;

use crate::pg_access_repo::queries::crm_company_access::{
    CRM_ACCESS_BATCH, team_role_to_access_level,
};
use crate::sql_types::TeamRole;
use entity_access_core::models::CrmEntityAccess;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

/// Resolve the access level a user has for a CRM contact, together with the
/// owning `team_id`.
///
/// Joins `crm_contacts` to the user's `team_user` membership on the
/// contact's team, so the returned `team_id` is the team that owns the
/// contact *and* that the user belongs to. Returns `None` when the user is
/// not on that team, or when the contact (or its parent company, if it has
/// one) is hidden and the user is a plain member — hiding a company
/// cascades to its contacts, so either flag suppresses access.
#[tracing::instrument(err, skip(pool, user_id))]
pub async fn get_crm_contact_access(
    pool: &PgPool,
    contact_id: &Uuid,
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<Option<CrmEntityAccess>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT
            (ct.hidden OR c.hidden IS TRUE) AS "hidden!",
            ct.team_id AS "team_id!",
            tu.team_role AS "role!: TeamRole"
        FROM crm_contacts ct
        LEFT JOIN crm_companies c
            ON c.id = ct.company_id
        JOIN team_user tu
            ON tu.team_id = ct.team_id
           AND tu.user_id = $1
           AND (tu.crm_access OR tu.team_role <> 'member')
        WHERE ct.id = $2
          AND (ct.visibility = 'team' OR ct.user_id = $1)
          AND (c.id IS NULL OR c.visibility = 'team' OR c.user_id = $1)
        "#,
        user_id.as_ref(),
        contact_id,
    )
    .fetch_optional(pool)
    .await?;

    Ok(row.and_then(|r| {
        team_role_to_access_level(r.role.into(), r.hidden).map(|access_level| CrmEntityAccess {
            access_level,
            team_id: r.team_id,
            team_role: r.role.into(),
        })
    }))
}

/// [`get_crm_contact_access`] for many contacts, keyed by contact; contacts
/// the user can't access are left out. One statement per
/// [`CRM_ACCESS_BATCH`] contacts instead of one per contact.
#[tracing::instrument(err, skip_all, fields(contact_count = contact_ids.len()))]
pub async fn get_crm_contacts_access(
    pool: &PgPool,
    contact_ids: &[Uuid],
    user_id: &MacroUserId<Lowercase<'_>>,
) -> Result<HashMap<Uuid, CrmEntityAccess>, sqlx::Error> {
    let mut access = HashMap::with_capacity(contact_ids.len());
    for batch in contact_ids.chunks(CRM_ACCESS_BATCH) {
        let rows = sqlx::query!(
            r#"
            SELECT
                ct.id AS "id!",
                (ct.hidden OR c.hidden IS TRUE) AS "hidden!",
                ct.team_id AS "team_id!",
                tu.team_role AS "role!: TeamRole"
            FROM crm_contacts ct
            LEFT JOIN crm_companies c
                ON c.id = ct.company_id
            JOIN team_user tu
                ON tu.team_id = ct.team_id
               AND tu.user_id = $1
               AND (tu.crm_access OR tu.team_role <> 'member')
            WHERE ct.id = ANY($2)
              AND (ct.visibility = 'team' OR ct.user_id = $1)
              AND (c.id IS NULL OR c.visibility = 'team' OR c.user_id = $1)
            "#,
            user_id.as_ref(),
            batch,
        )
        .fetch_all(pool)
        .await?;
        access.extend(rows.into_iter().filter_map(|r| {
            team_role_to_access_level(r.role.into(), r.hidden).map(|access_level| {
                (
                    r.id,
                    CrmEntityAccess {
                        access_level,
                        team_id: r.team_id,
                        team_role: r.role.into(),
                    },
                )
            })
        }));
    }
    Ok(access)
}

/// The contact each merged contact's old id names now, for the ids a merge
/// retired. Grants nothing: the caller still checks access to them.
#[tracing::instrument(err, skip_all, fields(id_count = contact_ids.len()))]
pub async fn get_merged_crm_contact_ids(
    pool: &PgPool,
    contact_ids: &[Uuid],
) -> Result<HashMap<Uuid, Uuid>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT retired_id, contact_id FROM crm_contact_aliases WHERE retired_id = ANY($1)",
        contact_ids,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.retired_id, row.contact_id))
        .collect())
}

/// Resolve team-scoped access to a visible CRM contact owned by the team.
///
/// A hidden contact or hidden parent company is not visible in team scope.
#[tracing::instrument(err, skip(pool))]
pub async fn get_team_crm_contact_access(
    pool: &PgPool,
    contact_id: &Uuid,
    team_id: &Uuid,
) -> Result<Option<CrmEntityAccess>, sqlx::Error> {
    // Keep the PK lookup before the team filter even when statistics are stale.
    sqlx::query_as!(
        CrmEntityAccess,
        r#"
        SELECT
            'view'::"AccessLevel" AS "access_level!: AccessLevel",
            ct.team_id AS "team_id!",
            'member'::team_role AS "team_role!: TeamRole"
        FROM (
            SELECT team_id, hidden, company_id, visibility FROM crm_contacts WHERE id = $1 OFFSET 0
        ) ct
        LEFT JOIN crm_companies c
          ON c.id = ct.company_id
        WHERE ct.team_id = $2
          AND ct.hidden = false
          AND c.hidden IS NOT TRUE
          AND ct.visibility = 'team'
          AND (c.id IS NULL OR c.visibility = 'team')
        "#,
        contact_id,
        team_id,
    )
    .fetch_optional(pool)
    .await
}
