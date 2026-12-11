//! Uncached membership policy facts for CRM services.

use crm_core::{companies_repo::CrmMemberAuthority, model::CrmError};
use sqlx::PgPool;
use uuid::Uuid;

#[tracing::instrument(name = "crm.member_access", skip_all, fields(team_id = %team_id), err)]
pub(super) async fn member_has_crm_access(
    pool: &PgPool,
    team_id: Uuid,
    user_id: &str,
) -> Result<bool, CrmError> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (
            SELECT 1 FROM team_user
            WHERE team_id = $1 AND user_id = $2
              AND (crm_access OR team_role <> 'member')
        ) AS "allowed!""#,
        team_id,
        user_id,
    )
    .fetch_one(pool)
    .await
    .map_err(|error| CrmError::StorageLayerError(error.into()))
}

/// The user's current team, whether they may use its CRM, and their
/// visibility revision in one read; `None` when they are in no team. The
/// revision is the team's less the advances the user made, so only records
/// others hid move it, and it never decreases.
#[tracing::instrument(name = "crm.current_member_authority", skip_all, err)]
pub(super) async fn current_member_authority(
    pool: &PgPool,
    user_id: &str,
) -> Result<Option<CrmMemberAuthority>, CrmError> {
    sqlx::query!(
        r#"
        SELECT tu.team_id,
               (tu.crm_access OR tu.team_role <> 'member') AS "allowed!",
               GREATEST(
                   COALESCE(
                       (SELECT s.visibility_revision FROM team_crm_settings s WHERE s.team_id = tu.team_id),
                       0
                   ) - tu.crm_own_visibility_advances,
                   0
               ) AS "visibility_revision!"
        FROM team_user tu
        WHERE tu.user_id = $1
        "#,
        user_id,
    )
    .fetch_optional(pool)
    .await
    .map(|row| {
        row.map(|row| {
            CrmMemberAuthority::new(
                row.team_id,
                row.allowed,
                u64::try_from(row.visibility_revision).unwrap_or(0),
            )
        })
    })
    .map_err(|error| CrmError::StorageLayerError(error.into()))
}

/// The user's current team and whether they may use its CRM, in one read;
/// `None` when they are in no team.
#[tracing::instrument(name = "crm.current_member_access", skip_all, err)]
pub(super) async fn current_member_access(
    pool: &PgPool,
    user_id: &str,
) -> Result<Option<(Uuid, bool)>, CrmError> {
    Ok(current_member_authority(pool, user_id)
        .await?
        .map(|authority| (authority.team_id, authority.allowed)))
}
