//! Read the complete policy from the durable identity shared by native and imported calls.

use models_permissions::share_permission::{
    LinkShare, SharePermissionV2, access_level::AccessLevel,
    channel_share_permission::ChannelSharePermission,
};
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

#[tracing::instrument(err, skip(pool))]
pub(super) async fn get(
    pool: &PgPool,
    call_id: &Uuid,
) -> Result<Option<SharePermissionV2>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    // The roster is scoped to one policy, but its number of channel grants can grow.
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *tx)
        .await?;
    let row = sqlx::query_file!("src/outbound/pg_call_repo/share_permissions.sql", call_id)
        .fetch_optional(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(row.map(|row| SharePermissionV2 {
        id: row.id,
        link_share: row.link_share,
        link_share_access_level: row.link_share_access_level,
        team_share_access_level: row.team_share_access_level,
        owner: row.owner,
        channel_share_permissions: Some(row.grants.0),
    }))
}
