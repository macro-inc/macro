//! Hydrate only the returned page from the shared typed review columns.

use std::collections::HashMap;

use foreign_entity::domain::models::{ForeignEntity, SourceId};
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::{models::CodeReviewStack, ports::GithubPullRequestRepository};

use super::PgGithubPullRequestRepo;

const REVIEW_METADATA_BATCH_SIZE: usize = 100;

impl PgGithubPullRequestRepo {
    pub(super) async fn hydrate_review_metadata(
        &self,
        entities: &mut [ForeignEntity],
        requesting_user: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        let viewer =
            requesting_user.and_then(|user| MacroUserIdStr::try_from(user.to_string()).ok());
        let mut resolved = HashMap::<
            (String, String, String),
            std::collections::BTreeMap<String, uuid::Uuid>,
        >::new();
        for batch in entities.chunks_mut(REVIEW_METADATA_BATCH_SIZE) {
            let keys: Vec<_> = batch
                .iter()
                .map(|entity| entity.foreign_entity_id.to_ascii_lowercase())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let mut tx = self.pool.begin().await?;
            sqlx::query!("SET LOCAL statement_timeout = '5s'")
                .execute(&mut *tx)
                .await?;
            let rows = sqlx::query!(
                r#"
                SELECT matched.github_key, matched.repository_id, matched.review_decision,
                       matched.requested_reviewer_github_user_ids, matched.reviews, matched.code_review_stack
                FROM unnest($1::text[]) AS requested(github_key)
                CROSS JOIN LATERAL (
                    SELECT github_key, repository_id, review_decision,
                           requested_reviewer_github_user_ids, reviews, code_review_stack
                    FROM github_pull_request
                    WHERE lower(github_key) = requested.github_key
                    LIMIT 2
                ) AS matched
                "#,
                &keys,
            )
            .fetch_all(&mut *tx)
            .await?;
            tx.commit().await?;
            let mut by_key = HashMap::new();
            for row in rows {
                by_key
                    .entry(row.github_key.to_ascii_lowercase())
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some(row));
            }
            for entity in batch {
                let Some(Some(row)) = by_key.get(&entity.foreign_entity_id.to_ascii_lowercase())
                else {
                    continue;
                };
                let repository_id = entity
                    .metadata
                    .get("repositoryId")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|id| i64::try_from(id).ok());
                if repository_id.is_some_and(|id| row.repository_id != Some(id))
                    || (repository_id.is_none() && row.github_key != entity.foreign_entity_id)
                {
                    continue;
                }
                let mut stack: Option<CodeReviewStack> = row
                    .code_review_stack
                    .clone()
                    .map(super::super::decode)
                    .transpose()?;
                let allowed = if let (Some(snapshot), Some(viewer)) = (&mut stack, &viewer) {
                    if snapshot.items.len() <= 1000
                        && matches!(entity.stored_for_auth_entity.as_str(), "team" | "user")
                    {
                        let keys = snapshot
                            .github_keys(&entity.foreign_entity_id)
                            .into_iter()
                            .map(|key| key.to_ascii_lowercase())
                            .collect::<Vec<_>>();
                        let cache_key = (
                            snapshot.id.clone(),
                            entity.stored_for_id.clone(),
                            entity.stored_for_auth_entity.clone(),
                        );
                        if !resolved.contains_key(&cache_key) {
                            let source = SourceId::new(
                                entity.stored_for_id.clone(),
                                entity.stored_for_auth_entity.clone(),
                            );
                            let ids = self.stack_pr_ids(&keys, &source, viewer).await?;
                            resolved.insert(cache_key.clone(), ids);
                        }
                        let ids = &resolved[&cache_key];
                        snapshot.set_macro_ids(&keys, ids);
                        ids.contains_key(&entity.foreign_entity_id.to_ascii_lowercase())
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !allowed {
                    stack = None;
                }
                let Some(metadata) = entity.metadata.as_object_mut() else {
                    continue;
                };
                if let Some(stack) = stack {
                    metadata.insert(
                        "stack".to_string(),
                        serde_json::to_value(stack)
                            .map_err(|error| sqlx::Error::Encode(error.into()))?,
                    );
                } else {
                    metadata.remove("stack");
                }
                metadata.insert(
                    "reviewDecision".to_string(),
                    serde_json::json!(row.review_decision),
                );
                metadata.insert(
                    "requestedReviewerGithubUserIds".to_string(),
                    serde_json::json!(row.requested_reviewer_github_user_ids),
                );
                metadata.insert("reviews".to_string(), row.reviews.clone());
            }
        }
        Ok(())
    }
}
