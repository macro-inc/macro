//! Uncached membership policy facts for CRM services.

use crm_core::model::CrmError;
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

/// The user's current team and whether they may use its CRM, in one read;
/// `None` when they are in no team.
#[cfg(feature = "outbound")]
#[tracing::instrument(name = "crm.current_member_access", skip_all, err)]
pub(super) async fn current_member_access(
    pool: &PgPool,
    user_id: &str,
) -> Result<Option<(Uuid, bool)>, CrmError> {
    sqlx::query!(
        r#"SELECT team_id, (crm_access OR team_role <> 'member') AS "allowed!"
               FROM team_user WHERE user_id = $1"#,
        user_id,
    )
    .fetch_optional(pool)
    .await
    .map(|row| row.map(|row| (row.team_id, row.allowed)))
    .map_err(|error| CrmError::StorageLayerError(error.into()))
}
