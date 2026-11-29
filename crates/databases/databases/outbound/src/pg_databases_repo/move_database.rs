use entity_access_db_utils::project_grants::{
    drop_project_grants, inherit_project_grants, refuse_filing,
};
use entity_access_db_utils::team_share;
use entity_kind::EntityType;
use sqlx::PgPool;
use uuid::Uuid;

use super::PgDatabasesRepoError;
use databases_core::models::DatabaseId;

/// File a live database in `project_id`, or at the root, swapping the grants
/// it inherited from its old folder for the new folder's; `false` when it
/// is trashed or gone.
pub(super) async fn move_database(
    pool: &PgPool,
    id: DatabaseId,
    project_id: Option<&str>,
) -> Result<bool, PgDatabasesRepoError> {
    let mut transaction = pool.begin().await?;
    // The team-share guard comes before any row lock, as its writer requires.
    team_share::acquire_guard(&mut transaction).await?;
    let Some(previous) = sqlx::query_scalar!(
        "SELECT project_id FROM database_entities WHERE database_id = $1 AND trashed_at IS NULL FOR UPDATE",
        id.into_uuid(),
    )
    .fetch_optional(&mut *transaction)
    .await?
    else {
        return Ok(false);
    };
    sqlx::query!(
        "UPDATE database_entities SET project_id = $2, updated_at = now() WHERE database_id = $1",
        id.into_uuid(),
        project_id,
    )
    .execute(&mut *transaction)
    .await?;
    // Checked against the grants it holds before the swap below.
    if let Some(project_id) = project_id {
        refuse_filing(
            &mut transaction,
            id.as_uuid(),
            EntityType::Database,
            &Uuid::parse_str(project_id)?,
        )
        .await?;
    }
    if let Some(previous) = previous {
        drop_project_grants(
            &mut transaction,
            id.as_uuid(),
            EntityType::Database,
            &Uuid::parse_str(&previous)?,
        )
        .await?;
    }
    if let Some(project_id) = project_id {
        inherit_project_grants(
            &mut transaction,
            id.as_uuid(),
            EntityType::Database,
            &Uuid::parse_str(project_id)?,
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(true)
}
