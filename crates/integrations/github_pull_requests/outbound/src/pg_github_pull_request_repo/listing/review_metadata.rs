//! Hydrate only the returned page from the shared typed review columns.

use std::collections::HashMap;

use foreign_entity_core::models::{ForeignEntity, SourceId};
use macro_user_id::user_id::MacroUserIdStr;

use github_pull_requests_core::{models::CodeReviewStack, ports::GithubPullRequestRepository};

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
                .map(|entity| entity.foreign_entity_id.clone())
                .collect();
            let repository_ids = batch
                .iter()
                .map(|entity| {
                    entity
                        .metadata
                        .get("repositoryId")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|id| i64::try_from(id).ok())
                        .filter(|id| *id > 0)
                        .unwrap_or(0)
                })
                .collect::<Vec<_>>();
            let numbers = keys
                .iter()
                .map(|key| {
                    key.rsplit_once("/pull/")
                        .and_then(|(_, number)| number.parse::<i64>().ok())
                        .filter(|number| *number > 0)
                        .unwrap_or(0)
                })
                .collect::<Vec<_>>();
            let source_ids = batch
                .iter()
                .map(|entity| entity.stored_for_id.clone())
                .collect::<Vec<_>>();
            let source_types = batch
                .iter()
                .map(|entity| entity.stored_for_auth_entity.clone())
                .collect::<Vec<_>>();
            let mut tx = self.pool.begin().await?;
            sqlx::query!("SET LOCAL statement_timeout = '5s'")
                .execute(&mut *tx)
                .await?;
            let rows = sqlx::query!(
                r#"
                SELECT requested.github_key AS "requested_key!",
                       requested.repository_id AS "requested_repository_id!",
                       requested.source_id AS "requested_source_id!", requested.source_type AS "requested_source_type!",
                       matched.github_key AS "github_key!", matched.review_decision,
                       matched.requested_reviewer_github_user_ids AS "requested_reviewer_github_user_ids!",
                       matched.reviews AS "reviews!", matched.code_review_stack
                FROM unnest($1::text[], $2::bigint[], $3::bigint[], $4::text[], $5::text[])
                    AS requested(github_key, repository_id, number, source_id, source_type)
                CROSS JOIN LATERAL (
                    SELECT github_key, review_decision, requested_reviewer_github_user_ids, reviews, code_review_stack
                    FROM (
                        SELECT github_key, review_decision, requested_reviewer_github_user_ids, reviews, code_review_stack
                        FROM github_pull_request
                        WHERE requested.repository_id > 0
                          AND repository_id = requested.repository_id AND number = requested.number
                        LIMIT 1
                    ) AS identity
                    WHERE lower(github_key) = lower(requested.github_key)
                    UNION ALL
                    SELECT github_key, review_decision, requested_reviewer_github_user_ids, reviews, code_review_stack
                    FROM github_pull_request
                    WHERE requested.repository_id = 0 AND github_key = requested.github_key
                ) AS matched
                "#,
                &keys,
                &repository_ids,
                &numbers,
                &source_ids,
                &source_types,
            )
            .fetch_all(&mut *tx)
            .await?;
            tx.commit().await?;
            let by_key = rows
                .into_iter()
                .map(|row| {
                    (
                        (
                            row.requested_key.clone(),
                            row.requested_repository_id,
                            row.requested_source_id.clone(),
                            row.requested_source_type.clone(),
                        ),
                        row,
                    )
                })
                .collect::<HashMap<_, _>>();
            for (index, entity) in batch.iter_mut().enumerate() {
                let Some(row) = by_key.get(&(
                    entity.foreign_entity_id.clone(),
                    repository_ids[index],
                    entity.stored_for_id.clone(),
                    entity.stored_for_auth_entity.clone(),
                )) else {
                    if let Some(metadata) = entity.metadata.as_object_mut() {
                        metadata.remove("reviewThreads");
                        metadata.remove("comments");
                    }
                    continue;
                };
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
                // Discussion is loaded explicitly by record ID, never fanned out over a page.
                // Use one projection for list and keyed Soup reads so normalized cache entries
                // cannot replace complete discussion with partial listing data.
                metadata.remove("reviewThreads");
                metadata.remove("comments");
            }
        }
        Ok(())
    }
}
