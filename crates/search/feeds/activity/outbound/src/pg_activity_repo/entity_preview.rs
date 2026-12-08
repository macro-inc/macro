//! Bounded entity previews, including sources inherited from merged records.

use activity_core::ports::{EntityActivityMap, EntityActivitySources};

use super::{PgActivityRepo, StoredRow};

impl PgActivityRepo {
    #[tracing::instrument(err, skip_all, fields(source_count = sources.len() as i64, limit = i64::from(limit)))]
    pub(super) async fn read_entity_activity(
        &self,
        sources: &EntityActivitySources,
        limit: u32,
    ) -> Result<EntityActivityMap, sqlx::Error> {
        if sources.is_empty() || limit == 0 {
            return Ok(EntityActivityMap::new());
        }
        let mut kinds = Vec::with_capacity(sources.len());
        let mut source_ids = Vec::with_capacity(sources.len());
        let mut current_ids = Vec::with_capacity(sources.len());
        for ((kind, source), (_, current)) in sources {
            kinds.push(kind.as_ref().to_owned());
            source_ids.push(source.clone());
            current_ids.push(current.clone());
        }
        // A bounded index page per source contains every possible top row.
        // Limit again per current entity in SQL so repeated merges do not
        // multiply the result sent back to the service.
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_file!(
            "src/pg_activity_repo/entity_preview.sql",
            &kinds,
            &source_ids,
            &current_ids,
            i64::from(limit),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut result = EntityActivityMap::new();
        for row in rows {
            let stored = StoredRow {
                id: row.id,
                agent_correlation_id: row.agent_correlation_id,
                agent_verb: row.agent_verb,
                actor_id: row.actor_id,
                action: row.action,
                action_payload: row.action_payload,
                subject_id: row.subject_id,
                entity_type: row.entity_type,
                entity_id: row.entity_id,
                occurred_at: row.occurred_at,
            };
            if let Some(record) = stored.decode() {
                result
                    .entry((record.entity_type, row.current_id))
                    .or_default()
                    .push(record);
            }
        }
        Ok(result)
    }
}
