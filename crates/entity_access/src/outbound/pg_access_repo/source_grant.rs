//! Whether a user's own sources hold a grant on an entity.

use super::{PgAccessRepository, user_source_ids};
use crate::domain::{
    models::{AccessError, EntityType},
    ports::SourceGrantRepository,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use uuid::Uuid;

impl SourceGrantRepository for PgAccessRepository {
    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn has_source_grant(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<bool, AccessError> {
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;

        let has_grant = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM entity_access
                WHERE entity_id = $1
                  AND entity_type = $2
                  AND source_id = ANY($3)
            ) AS "has_grant!"
            "#,
            entity_id,
            entity_type.as_ref(),
            &source_ids.0,
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(has_grant)
    }
}
