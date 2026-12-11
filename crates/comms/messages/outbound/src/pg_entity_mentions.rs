//! Postgres storage of the entity mentions a source records.

use messages_core::entity_mentions::{EntityMentions, NewEntityMention};
use rootcause::prelude::ResultExt as _;
use sqlx::PgPool;

#[cfg(test)]
mod test;

/// Records entity mentions in MacroDB.
#[derive(Clone)]
pub struct PgEntityMentions {
    pool: PgPool,
}

impl PgEntityMentions {
    /// Write through `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl EntityMentions for PgEntityMentions {
    #[tracing::instrument(skip(self, mentions), fields(mention_count = mentions.len()))]
    async fn record_mentions(
        &self,
        source_entity_type: &str,
        source_entity_id: &str,
        user_id: Option<&str>,
        mentions: &[NewEntityMention],
    ) -> Result<u64, rootcause::Report> {
        if mentions.is_empty() {
            return Ok(0);
        }

        let ids: Vec<uuid::Uuid> = mentions
            .iter()
            .map(|_| macro_uuid::generate_uuid_v7())
            .collect();
        let entity_types: Vec<String> = mentions
            .iter()
            .map(|mention| mention.entity_type.clone())
            .collect();
        let entity_ids: Vec<String> = mentions
            .iter()
            .map(|mention| mention.entity_id.clone())
            .collect();

        let source_entity_types: Vec<String> = vec![source_entity_type.to_string(); mentions.len()];
        let source_entity_ids: Vec<String> = vec![source_entity_id.to_string(); mentions.len()];
        let user_ids: Vec<Option<String>> = vec![user_id.map(str::to_string); mentions.len()];

        let result = sqlx::query!(
            r#"
            INSERT INTO comms_entity_mentions (id, source_entity_type, source_entity_id, entity_type, entity_id, user_id)
            SELECT * FROM UNNEST($1::uuid[], $2::varchar[], $3::varchar[], $4::varchar[], $5::varchar[], $6::varchar[])
            "#,
            &ids,
            &source_entity_types,
            &source_entity_ids,
            &entity_types,
            &entity_ids,
            &user_ids as &[Option<String>],
        )
        .execute(&self.pool)
        .await
        .context("unable to record entity mentions")?;

        Ok(result.rows_affected())
    }

    #[tracing::instrument(skip(self))]
    async fn delete_mentions_by_source(
        &self,
        source_entity_ids: &[String],
    ) -> Result<u64, rootcause::Report> {
        let result = sqlx::query!(
            r#"
            DELETE FROM comms_entity_mentions
            WHERE source_entity_id = ANY($1)
            "#,
            source_entity_ids,
        )
        .execute(&self.pool)
        .await
        .context("unable to delete entity mentions")?;

        Ok(result.rows_affected())
    }
}
