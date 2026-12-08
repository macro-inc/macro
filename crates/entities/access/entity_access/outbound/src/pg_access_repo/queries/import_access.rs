//! Import checks: the caller's team membership read in the same statement as
//! their access to one CRM entity.
//!
//! An import names the team it was planned for and classifies a refusal by
//! the caller's membership: left the team, or lost CRM access in it. The
//! interactive checks drop an ineligible membership before deciding the
//! entity, so a separate membership read could disagree with them. These
//! read both from one snapshot, and decide the entity as the interactive
//! checks do (`pipeline_access`, `crm_company_access`, `crm_contact_access`).

use super::crm_company_access::team_role_to_access_level;
use entity_access_core::models::{
    AccessLevel, CrmEntityAccess, ImportAccess, ImportMembership, TeamRole,
};
use sqlx::PgPool;
use uuid::Uuid;

fn membership(
    team_id: Option<Uuid>,
    team_role: Option<TeamRole>,
    crm_allowed: Option<bool>,
) -> Option<ImportMembership> {
    Some(ImportMembership {
        team_id: team_id?,
        team_role: team_role?,
        crm_allowed: crm_allowed?,
    })
}

/// A CRM record's owning team and visibility, decided for `member` as the
/// interactive checks decide it: a member of the owning team who may use its
/// CRM, and not a plain member of it when the record is hidden.
fn record_access(
    member: Option<ImportMembership>,
    record_team: Option<Uuid>,
    hidden: Option<bool>,
) -> Option<CrmEntityAccess> {
    let member = member.filter(|member| member.crm_allowed)?;
    let team_id = record_team.filter(|team| *team == member.team_id)?;
    team_role_to_access_level(member.team_role, hidden?).map(|access_level| CrmEntityAccess {
        access_level,
        team_id,
        team_role: member.team_role,
    })
}

/// The caller's membership and their highest grant on `pipeline_id`. Grants
/// count from the caller, their active channels, and their team only while
/// they may use its CRM (as `pipeline_access::user_sources`).
#[tracing::instrument(err, skip(pool, user_id))]
pub async fn import_pipeline_access(
    pool: &PgPool,
    pipeline_id: Uuid,
    user_id: &str,
) -> Result<ImportAccess<Option<AccessLevel>>, sqlx::Error> {
    let mut tx = Box::pin(pool.begin()).await?;
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *tx)
        .await?;
    // The pipeline's few grants are read through their entity key behind a
    // fence. A channel grant is matched against the caller's channel
    // participations: the generic plan hashes all of the caller's active
    // participations (about 4.5k for the heaviest measured caller) rather
    // than probing once per grant, which stays bounded by that one user.
    let row = sqlx::query!(
        r#"
        SELECT
            member.team_id AS "team_id?",
            member.team_role AS "team_role?: crate::sql_types::TeamRole",
            member.crm_allowed AS "crm_allowed?",
            (
                SELECT max(grant_row.access_level)
                FROM (
                    SELECT ea.access_level, ea.source_id, ea.source_type
                    FROM entity_access ea
                    WHERE ea.entity_id = $1 AND ea.entity_type = 'crm_pipeline'
                    OFFSET 0
                ) grant_row
                WHERE grant_row.source_id = $2
                   OR (member.crm_allowed AND grant_row.source_id = member.team_id::text)
                   OR EXISTS (
                       SELECT 1 FROM comms_channel_participants cp
                       WHERE cp.channel_id = CASE WHEN grant_row.source_type = 'channel'
                                                  THEN grant_row.source_id::uuid END
                         AND cp.user_id = $2
                         AND cp.left_at IS NULL
                   )
            ) AS "access_level?: crate::sql_types::AccessLevel"
        FROM (SELECT 1) AS one
        LEFT JOIN LATERAL (
            SELECT tu.team_id, tu.team_role, (tu.crm_access OR tu.team_role <> 'member') AS crm_allowed
            FROM team_user tu
            WHERE tu.user_id = $2
        ) member ON true
        "#,
        pipeline_id,
        user_id,
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ImportAccess {
        membership: membership(row.team_id, row.team_role.map(Into::into), row.crm_allowed),
        access: row.access_level.map(Into::into),
    })
}

/// The caller's membership and their access to the CRM company `company_id`.
#[tracing::instrument(err, skip(pool, user_id))]
pub async fn import_company_access(
    pool: &PgPool,
    company_id: Uuid,
    user_id: &str,
) -> Result<ImportAccess<Option<CrmEntityAccess>>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT
            tu.team_id AS "member_team_id?",
            tu.team_role AS "team_role?: crate::sql_types::TeamRole",
            (tu.crm_access OR tu.team_role <> 'member') AS "crm_allowed?",
            c.team_id AS "company_team_id?",
            c.hidden AS "hidden?"
        FROM (SELECT 1) AS one
        LEFT JOIN team_user tu ON tu.user_id = $1
        LEFT JOIN crm_companies c ON c.id = $2
            AND (c.visibility = 'team' OR c.user_id = $1)
        "#,
        user_id,
        company_id,
    )
    .fetch_one(pool)
    .await?;
    let membership = membership(
        row.member_team_id,
        row.team_role.map(Into::into),
        row.crm_allowed,
    );
    Ok(ImportAccess {
        membership,
        access: record_access(membership, row.company_team_id, row.hidden),
    })
}

/// The caller's membership and their access to the CRM contact `contact_id`:
/// hidden when it or its company is.
#[tracing::instrument(err, skip(pool, user_id))]
pub async fn import_contact_access(
    pool: &PgPool,
    contact_id: Uuid,
    user_id: &str,
) -> Result<ImportAccess<Option<CrmEntityAccess>>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT
            tu.team_id AS "member_team_id?",
            tu.team_role AS "team_role?: crate::sql_types::TeamRole",
            (tu.crm_access OR tu.team_role <> 'member') AS "crm_allowed?",
            ct.team_id AS "contact_team_id?",
            (ct.hidden OR c.hidden IS TRUE) AS "hidden?"
        FROM (SELECT 1) AS one
        LEFT JOIN team_user tu ON tu.user_id = $1
        LEFT JOIN crm_contacts ct ON ct.id = $2
            AND (ct.visibility = 'team' OR ct.user_id = $1)
            AND NOT EXISTS (
                SELECT 1 FROM (
                    SELECT visibility, user_id FROM crm_companies
                    WHERE id = ct.company_id OFFSET 0
                ) parent
                WHERE parent.visibility = 'private'
                  AND parent.user_id <> $1
            )
        LEFT JOIN crm_companies c ON c.id = ct.company_id
        "#,
        user_id,
        contact_id,
    )
    .fetch_one(pool)
    .await?;
    let membership = membership(
        row.member_team_id,
        row.team_role.map(Into::into),
        row.crm_allowed,
    );
    Ok(ImportAccess {
        membership,
        access: record_access(membership, row.contact_team_id, row.hidden),
    })
}
