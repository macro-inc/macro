//! Atomic cooldown and fetch-start-fenced review-thread persistence.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::models::GithubPullRequestReviewThread;

use super::PgGithubPullRequestRepo;

impl PgGithubPullRequestRepo {
    #[tracing::instrument(
        name = "github.review_threads.cooldown",
        skip_all,
        fields(repository_id, number),
        err
    )]
    pub(super) async fn begin_thread_fetch(
        &self,
        repository_id: i64,
        number: i64,
    ) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let fetched_at = sqlx::query_scalar!(
            r#"UPDATE github_pull_request
               SET review_threads_fetched_at = clock_timestamp()
               WHERE repository_id = $1 AND number = $2
                 AND (review_threads_fetched_at IS NULL
                      OR review_threads_fetched_at < clock_timestamp() - interval '5 seconds')
               RETURNING review_threads_fetched_at AS "fetched_at!""#,
            repository_id,
            number,
        )
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(fetched_at)
    }

    #[tracing::instrument(name = "github.review_threads.persist", skip_all, fields(repository_id, number, thread_count = threads.len() as i64), err)]
    pub(super) async fn save_review_threads(
        &self,
        repository_id: i64,
        number: i64,
        installation_id: i64,
        threads: &[GithubPullRequestReviewThread],
        comments: &[crate::domain::models::GithubPullRequestComment],
        observed_at: DateTime<Utc>,
    ) -> Result<BTreeMap<String, Vec<Uuid>>, sqlx::Error> {
        if repository_id <= 0
            || number <= 0
            || installation_id <= 0
            || !crate::domain::models::valid_review_threads(threads, comments)
        {
            return Err(sqlx::Error::Protocol(
                "invalid review-thread snapshot".into(),
            ));
        }
        let snapshot =
            serde_json::to_value(threads).map_err(|error| sqlx::Error::Encode(error.into()))?;
        let comments =
            serde_json::to_value(comments).map_err(|error| sqlx::Error::Encode(error.into()))?;
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_file!(
            "src/outbound/pg_github_pull_request_repo/update_review_threads.sql",
            repository_id,
            number,
            snapshot,
            observed_at,
            comments,
            installation_id,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut changed = BTreeMap::<String, Vec<Uuid>>::new();
        for row in rows {
            let ids = changed.entry(row.github_key).or_default();
            if let Some(id) = row.id {
                ids.push(id);
            }
        }
        Ok(changed)
    }
}
