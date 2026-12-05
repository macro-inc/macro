//! PostgreSQL storage for the typed columns of GitHub pull requests.

mod changesets;
mod facets;
mod index;
mod listing;
mod review_threads;
#[cfg(test)]
mod test;

use sqlx::PgPool;
use std::time::Duration;

use crate::domain::{
    models::{
        CodeReviewStack, GitRef, GithubPullRequestRow, GithubPullRequestStackUpdate,
        GithubPullRequestStatus, GithubPullRequestWrite,
    },
    ports::GithubPullRequestRepository,
};

/// Stores pull request rows in the `github_pull_request` table.
#[derive(Clone)]
pub struct PgGithubPullRequestRepo {
    pool: PgPool,
    locks: PgPool,
    thread_locks: PgPool,
}

impl PgGithubPullRequestRepo {
    /// Create a repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        // Guards span provider calls, so neither holders nor waiters use data connections.
        let locks = sqlx::postgres::PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(90))
            .connect_lazy_with(
                (*pool.connect_options())
                    .clone()
                    .options([("lock_timeout", "5s"), ("statement_timeout", "10s")]),
            );
        // Long thread reads cannot consume stack-guard or ordinary data connections.
        let thread_locks = sqlx::postgres::PgPoolOptions::new()
            .max_connections(4)
            .acquire_timeout(Duration::from_secs(5))
            .connect_lazy_with(
                (*pool.connect_options())
                    .clone()
                    .options([("lock_timeout", "5s"), ("statement_timeout", "10s")]),
            );
        Self {
            pool,
            locks,
            thread_locks,
        }
    }
}

impl GithubPullRequestRepository for PgGithubPullRequestRepo {
    type Err = sqlx::Error;

    #[tracing::instrument(skip_all, fields(source_count = tracing::field::Empty), err)]
    async fn stored_sources(
        &self,
        github_key: &str,
    ) -> Result<Vec<foreign_entity::domain::models::SourceId>, Self::Err> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query!(
            r#"SELECT DISTINCT stored_for_id, stored_for_auth_entity
               FROM foreign_entity
               WHERE foreign_entity_source = 'github_pull_request'
                 AND lower(foreign_entity_id) = lower($1)"#,
            github_key,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::Span::current().record("source_count", rows.len() as i64);
        Ok(rows
            .into_iter()
            .map(|row| {
                foreign_entity::domain::models::SourceId::new(
                    row.stored_for_id,
                    row.stored_for_auth_entity,
                )
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self))]
    async fn github_key_for(
        &self,
        repository_id: i64,
        number: i64,
    ) -> Result<Option<String>, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT github_key
            FROM github_pull_request
            WHERE repository_id = $1 AND number = $2
            "#,
            repository_id,
            number,
        )
        .fetch_optional(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self, update), fields(github_key = %update.github_key))]
    async fn upsert_row(&self, update: &GithubPullRequestWrite) -> Result<(), Self::Err> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        // Lock the key before reading, including when no row exists yet.
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended(lower($1), 0))",
            update.github_key
        )
        .execute(&mut *tx)
        .await?;
        let stored = sqlx::query!(
            r#"SELECT github_key, repository_id, number, owner, repo, title, status,
                      draft, author_github_user_id, author_login,
                      requested_reviewer_github_user_ids, participant_github_user_ids,
                      github_updated_at, github_created_at, requested_reviewers, default_branch,
                      assignees, labels, reviews,
                      base_ref, base_sha, head_ref, head_sha,
                      review_threads_installation_id
               FROM github_pull_request
               WHERE github_key = $1
                  OR (lower(github_key) = lower($1) AND repository_id = $2 AND number = $3)
               ORDER BY github_key
               FOR UPDATE"#,
            update.github_key,
            update.repository_id,
            update.number,
        )
        .fetch_all(&mut *tx)
        .await?;
        // Index initialization can win after follow_rename observed no row. A case-only
        // fallback retains the stored key; a real rename still belongs to follow_rename.
        if stored.len() > 1
            || stored.iter().any(|row| {
                row.number != update.number
                    || matches!(
                        (row.repository_id, update.repository_id),
                        (Some(stored_id), Some(incoming_id)) if stored_id != incoming_id
                    )
            })
        {
            return Err(sqlx::Error::Protocol(
                "pull request typed identity conflict".into(),
            ));
        }
        if stored.is_empty() && sqlx::query_scalar!(
            "SELECT github_key FROM github_pull_request WHERE lower(github_key) = lower($1) LIMIT 1 FOR UPDATE",
            update.github_key,
        ).fetch_optional(&mut *tx).await?.is_some() {
            return Err(sqlx::Error::Protocol("pull request case-variant identity conflict".into()));
        }
        let stored = stored.into_iter().next();
        let decode = |value: serde_json::Value| {
            serde_json::from_value(value).map_err(|error| sqlx::Error::Decode(error.into()))
        };
        let existing = stored
            .map(|stored| -> Result<GithubPullRequestRow, sqlx::Error> {
                let status = stored
                    .status
                    .map(|status| {
                        serde_json::from_value::<GithubPullRequestStatus>(
                            serde_json::Value::String(status),
                        )
                        .map_err(|error| sqlx::Error::Decode(error.into()))
                    })
                    .transpose()?;
                let reviews: Vec<crate::domain::models::GithubPullRequestReview> =
                    decode(stored.reviews)?;
                let requested_reviewer_github_user_ids = stored.requested_reviewer_github_user_ids;
                let review_decision =
                    crate::domain::models::GithubPullRequestReviewDecision::derive(
                        &reviews,
                        &requested_reviewer_github_user_ids,
                    );
                Ok(GithubPullRequestRow {
                    github_key: stored.github_key,
                    repository_id: stored.repository_id,
                    number: stored.number,
                    owner: stored.owner,
                    repo: stored.repo,
                    title: stored.title,
                    status,
                    draft: stored.draft,
                    author_github_user_id: stored.author_github_user_id,
                    author_login: stored.author_login,
                    requested_reviewer_github_user_ids,
                    participant_github_user_ids: stored.participant_github_user_ids,
                    github_updated_at: stored.github_updated_at,
                    github_created_at: stored.github_created_at,
                    requested_reviewers: serde_json::from_value(stored.requested_reviewers)
                        .map_err(|error| sqlx::Error::Decode(error.into()))?,
                    default_branch: stored.default_branch,
                    assignees: serde_json::from_value(stored.assignees)
                        .map_err(|error| sqlx::Error::Decode(error.into()))?,
                    labels: serde_json::from_value(stored.labels)
                        .map_err(|error| sqlx::Error::Decode(error.into()))?,
                    reviews,
                    review_decision,
                    review_threads: None,
                    review_thread_comments: None,
                    review_threads_observed_at: None,
                    review_threads_installation_id: stored.review_threads_installation_id,
                    base: (stored.base_ref.is_some() || stored.base_sha.is_some()).then_some(
                        GitRef {
                            name: stored.base_ref,
                            sha: stored.base_sha,
                        },
                    ),
                    head: (stored.head_ref.is_some() || stored.head_sha.is_some()).then_some(
                        GitRef {
                            name: stored.head_ref,
                            sha: stored.head_sha,
                        },
                    ),
                })
            })
            .transpose()?;
        let row = update.merge(existing);
        let json = |value: serde_json::Result<serde_json::Value>| {
            value.map_err(|error| sqlx::Error::Encode(error.into()))
        };
        let assignees = json(serde_json::to_value(&row.assignees))?;
        let requested_reviewers = json(serde_json::to_value(&row.requested_reviewers))?;
        let labels = json(serde_json::to_value(&row.labels))?;
        let reviews = json(serde_json::to_value(&row.reviews))?;
        sqlx::query!(
            r#"
            INSERT INTO github_pull_request (
                github_key,
                repository_id,
                number,
                owner,
                repo,
                title,
                status,
                draft,
                author_github_user_id,
                author_login,
                requested_reviewer_github_user_ids,
                participant_github_user_ids,
                github_updated_at,
                assignees,
                labels,
                reviews,
                review_decision,
                base_ref,
                base_sha,
                head_ref,
                head_sha,
                github_created_at,
                requested_reviewers,
                default_branch
            )
            VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                $14::jsonb, $15::jsonb, $16::jsonb, $17, $18, $19, $20, $21,
                $24, $25::jsonb, $26
            )
            ON CONFLICT (github_key) DO UPDATE SET
                repository_id = COALESCE(EXCLUDED.repository_id, github_pull_request.repository_id),
                number = EXCLUDED.number,
                owner = EXCLUDED.owner,
                repo = EXCLUDED.repo,
                title = EXCLUDED.title,
                status = EXCLUDED.status,
                draft = EXCLUDED.draft,
                author_github_user_id = EXCLUDED.author_github_user_id,
                author_login = EXCLUDED.author_login,
                requested_reviewer_github_user_ids = EXCLUDED.requested_reviewer_github_user_ids,
                participant_github_user_ids = EXCLUDED.participant_github_user_ids,
                github_updated_at = EXCLUDED.github_updated_at,
                github_created_at = EXCLUDED.github_created_at,
                requested_reviewers = EXCLUDED.requested_reviewers,
                default_branch = EXCLUDED.default_branch,
                assignees = EXCLUDED.assignees,
                labels = EXCLUDED.labels,
                reviews = EXCLUDED.reviews,
                review_decision = EXCLUDED.review_decision,
                base_ref = CASE WHEN $22::bool THEN EXCLUDED.base_ref ELSE github_pull_request.base_ref END,
                base_sha = CASE WHEN $22::bool THEN EXCLUDED.base_sha ELSE github_pull_request.base_sha END,
                head_ref = CASE WHEN $23::bool THEN EXCLUDED.head_ref ELSE github_pull_request.head_ref END,
                head_sha = CASE WHEN $23::bool THEN EXCLUDED.head_sha ELSE github_pull_request.head_sha END,
                updated_at = NOW()
            "#,
            row.github_key,
            row.repository_id,
            row.number,
            row.owner,
            row.repo,
            row.title.as_deref(),
            row.status.map(|status| status.as_str()),
            row.draft,
            row.author_github_user_id.as_deref(),
            row.author_login.as_deref(),
            &row.requested_reviewer_github_user_ids,
            &row.participant_github_user_ids,
            row.github_updated_at,
            assignees,
            labels,
            reviews,
            row.review_decision.map(|decision| decision.as_str()),
            row.base.as_ref().and_then(|base| base.name.as_deref()),
            row.base.as_ref().and_then(|base| base.sha.as_deref()),
            row.head.as_ref().and_then(|head| head.name.as_deref()),
            row.head.as_ref().and_then(|head| head.sha.as_deref()),
            row.base.is_some(),
            row.head.is_some(),
            row.github_created_at,
            requested_reviewers,
            row.default_branch.as_deref(),
        )
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn rename_row(&self, from: &str, to: &str) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            WITH taken AS (
                SELECT 1 FROM github_pull_request WHERE github_key = $2
            ),
            removed AS (
                DELETE FROM github_pull_request
                WHERE github_key = $1 AND EXISTS (SELECT 1 FROM taken)
            )
            UPDATE github_pull_request
            SET github_key = $2, updated_at = NOW()
            WHERE github_key = $1 AND NOT EXISTS (SELECT 1 FROM taken)
            "#,
            from,
            to,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn pull_request_row(
        &self,
        github_key: &str,
    ) -> Result<Option<GithubPullRequestRow>, Self::Err> {
        let Some(row) = sqlx::query!(
            r#"
            SELECT
                github_key,
                repository_id,
                number,
                owner,
                repo,
                title,
                status,
                draft,
                author_github_user_id,
                author_login,
                requested_reviewer_github_user_ids,
                participant_github_user_ids,
                github_updated_at,
                github_created_at,
                requested_reviewers,
                default_branch,
                assignees,
                labels,
                reviews,
                review_decision,
                base_ref,
                base_sha,
                head_ref,
                head_sha,
                review_threads,
                review_thread_comments,
                review_threads_observed_at,
                review_threads_installation_id
            FROM github_pull_request
            WHERE github_key = $1
            "#,
            github_key,
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };

        Ok(Some(GithubPullRequestRow {
            github_key: row.github_key,
            repository_id: row.repository_id,
            number: row.number,
            owner: row.owner,
            repo: row.repo,
            title: row.title,
            status: row
                .status
                .map(|status| decode(serde_json::Value::String(status)))
                .transpose()?,
            draft: row.draft,
            author_github_user_id: row.author_github_user_id,
            author_login: row.author_login,
            requested_reviewer_github_user_ids: row.requested_reviewer_github_user_ids,
            participant_github_user_ids: row.participant_github_user_ids,
            github_updated_at: row.github_updated_at,
            github_created_at: row.github_created_at,
            requested_reviewers: decode(row.requested_reviewers)?,
            default_branch: row.default_branch,
            assignees: decode(row.assignees)?,
            labels: decode(row.labels)?,
            reviews: decode(row.reviews)?,
            review_threads: row.review_threads.map(decode).transpose()?,
            review_thread_comments: row.review_thread_comments.map(decode).transpose()?,
            review_threads_observed_at: row.review_threads_observed_at,
            review_threads_installation_id: row.review_threads_installation_id,
            review_decision: row
                .review_decision
                .map(|decision| decode(serde_json::Value::String(decision)))
                .transpose()?,
            base: git_ref(row.base_ref, row.base_sha),
            head: git_ref(row.head_ref, row.head_sha),
        }))
    }

    async fn lock_review_thread_sync(
        &self,
        repository_id: i64,
        number: i64,
    ) -> Result<Box<dyn Send>, Self::Err> {
        self.review_thread_lock(repository_id, number).await
    }

    async fn update_review_threads(
        &self,
        repository_id: i64,
        number: i64,
        installation_id: i64,
        threads: &[crate::domain::models::GithubPullRequestReviewThread],
        comments: &[crate::domain::models::GithubPullRequestComment],
        observed_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<std::collections::BTreeMap<String, Vec<uuid::Uuid>>, Self::Err> {
        self.save_review_threads(
            repository_id,
            number,
            installation_id,
            threads,
            comments,
            observed_at,
        )
        .await
    }
    async fn acknowledge_review_threads(
        &self,
        repository_id: i64,
        number: i64,
        installation_id: i64,
        observed_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            "UPDATE github_pull_request SET review_threads_publish_pending = false WHERE repository_id = $1 AND number = $2 AND review_threads_installation_id = $3 AND review_threads_observed_at = $4",
            repository_id,
            number,
            installation_id,
            observed_at,
        ).execute(&self.pool).await?;
        Ok(())
    }

    async fn review_thread_source_visible(
        &self,
        installation_id: i64,
        source: &foreign_entity::domain::models::SourceId,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> Result<bool, Self::Err> {
        let team_id = if source.auth_entity == "team" {
            uuid::Uuid::parse_str(&source.id).ok()
        } else {
            None
        };
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT 1 FROM (
                    SELECT source_id FROM github_app_installation
                    WHERE id = $1 AND source_id = $2
                      AND source_type = CASE $3
                          WHEN 'user' THEN 'user'::github_app_installation_source_type
                          WHEN 'team' THEN 'team'::github_app_installation_source_type
                      END
                    LIMIT 1 OFFSET 0
                ) installation
                WHERE (($3 = 'user' AND $2 = $4)
                       OR ($3 = 'team' AND EXISTS (
                           SELECT 1 FROM team_user WHERE team_id = $5 AND user_id = $4
                       )))
            ) AS "visible!""#,
            installation_id.to_string(),
            source.id,
            source.auth_entity,
            viewer.as_ref(),
            team_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    #[tracing::instrument(skip_all, err)]
    async fn lock_stack_sync(&self, repository: &str) -> Result<Box<dyn Send>, Self::Err> {
        let mut tx = self.locks.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('github_pull_request_stack:' || lower($1::text), 0))",
            repository
        )
        .execute(&mut *tx)
        .await?;
        // Dropping the opaque transaction rolls it back and releases its advisory lock.
        Ok(Box::new(tx))
    }

    #[tracing::instrument(skip_all, err)]
    async fn stored_stack(&self, github_key: &str) -> Result<Option<CodeReviewStack>, Self::Err> {
        sqlx::query_scalar!(
            "SELECT code_review_stack FROM github_pull_request WHERE github_key = $1",
            github_key
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten()
        .map(decode)
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(count = github_keys.len() as i64), err)]
    async fn stored_stacks(
        &self,
        repository_id: i64,
        github_keys: &[String],
    ) -> Result<std::collections::BTreeMap<String, Option<CodeReviewStack>>, Self::Err> {
        if github_keys.len() > 1000 {
            return Err(sqlx::Error::Protocol(
                "stack snapshot batch exceeds 1000".into(),
            ));
        }
        let normalized_keys = github_keys
            .iter()
            .map(|key| key.to_ascii_lowercase())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let numbers = normalized_keys
            .iter()
            .map(|key| {
                key.rsplit_once("/pull/")
                    .and_then(|(_, number)| number.parse::<i64>().ok())
                    .filter(|number| *number > 0)
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| sqlx::Error::Protocol("invalid stack key".into()))?;
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query!(
            r#"SELECT matched.github_key, matched.repository_id, matched.code_review_stack
               FROM unnest($1::text[], $2::bigint[]) AS requested(github_key, number)
               CROSS JOIN LATERAL (
                   SELECT github_key, repository_id, code_review_stack
                   FROM (
                       SELECT github_key, repository_id, code_review_stack
                       FROM github_pull_request
                       WHERE repository_id = $3 AND number = requested.number
                       LIMIT 1
                   ) AS identity
                   WHERE lower(github_key) = requested.github_key
               ) AS matched"#,
            &normalized_keys,
            &numbers,
            repository_id
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut canonical_keys = std::collections::BTreeSet::new();
        if rows
            .iter()
            .any(|row| !canonical_keys.insert(row.github_key.to_ascii_lowercase()))
        {
            return Err(sqlx::Error::Protocol("ambiguous stored stack keys".into()));
        }
        rows.into_iter()
            .map(|row| {
                Ok((
                    row.github_key,
                    row.code_review_stack.map(decode).transpose()?,
                ))
            })
            .collect()
    }

    #[tracing::instrument(skip_all, fields(count = updates.len()), err)]
    async fn update_stacks(
        &self,
        repository_id: i64,
        updates: &[GithubPullRequestStackUpdate],
    ) -> Result<std::collections::BTreeMap<String, Vec<uuid::Uuid>>, Self::Err> {
        if updates.len() > 2000 {
            return Err(sqlx::Error::Protocol(
                "code-review stack batch exceeds 2000".into(),
            ));
        }
        let mut keys = std::collections::BTreeSet::new();
        if updates
            .iter()
            .any(|update| !keys.insert(&update.github_key))
        {
            return Err(sqlx::Error::Protocol(
                "duplicate code-review stack key".into(),
            ));
        }
        if updates.is_empty() {
            return Ok(Default::default());
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let mut changed = std::collections::BTreeMap::<String, Vec<uuid::Uuid>>::new();
        // A maximum-size snapshot repeated for 2,000 members exceeds PostgreSQL's
        // JSONB-array limit. Bound each encoded payload but commit all chunks together.
        for batch in updates.chunks(100) {
            let json = batch
                .iter()
                .map(|update| {
                    let mut stack = update.stack.clone();
                    if let Some(stack) = &mut stack {
                        for item in &mut stack.items {
                            item.macro_pr_id = None;
                        }
                    }
                    serde_json::json!({
                        "github_key": update.github_key,
                        "code_review_stack": stack,
                    })
                })
                .collect::<Vec<_>>();
            let json = serde_json::Value::Array(json);
            let rows = sqlx::query_file!(
                "src/outbound/pg_github_pull_request_repo/update_stacks.sql",
                json,
                repository_id
            )
            .fetch_all(&mut *tx)
            .await?;
            for row in rows {
                let ids = changed.entry(row.github_key).or_default();
                if let Some(id) = row.id {
                    ids.push(id);
                }
            }
        }
        tx.commit().await?;
        Ok(changed)
    }

    #[tracing::instrument(skip_all, fields(ids_asked = github_user_ids.len() as i64, ids_linked = tracing::field::Empty), err)]
    async fn linked_macro_users(
        &self,
        github_user_ids: &[String],
        source: &foreign_entity::domain::models::SourceId,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> Result<std::collections::BTreeMap<String, String>, Self::Err> {
        let team_id = if source.auth_entity == "team" {
            Some(
                uuid::Uuid::parse_str(&source.id)
                    .map_err(|_| sqlx::Error::Protocol("invalid PR source team".into()))?,
            )
        } else {
            None
        };
        let source_user = (source.auth_entity == "user").then_some(source.id.as_str());
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        // Prefer the viewer before expanding shared GitHub accounts. Materialize the
        // link-derived user set before filtering its team, so stale statistics cannot
        // turn a people lookup into a scan of every member of the source team.
        let rows = sqlx::query_file!(
            "src/outbound/pg_github_pull_request_repo/linked_macro_users.sql",
            github_user_ids,
            source_user,
            team_id,
            viewer.as_ref(),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let linked = rows
            .into_iter()
            .map(|row| (row.github_user_id, row.macro_id))
            .collect::<std::collections::BTreeMap<_, _>>();
        tracing::Span::current().record("ids_linked", linked.len() as i64);
        Ok(linked)
    }
    #[tracing::instrument(skip_all, fields(requested = github_keys.len() as i64), err)]
    async fn stack_pr_ids(
        &self,
        github_keys: &[String],
        source: &foreign_entity::domain::models::SourceId,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> Result<std::collections::BTreeMap<String, uuid::Uuid>, Self::Err> {
        if github_keys.len() > 1000 {
            return Err(sqlx::Error::Protocol(
                "code-review stack exceeds the lookup limit".into(),
            ));
        }
        let team_id = match source.auth_entity.as_str() {
            "team" => Some(
                uuid::Uuid::parse_str(&source.id)
                    .map_err(|_| sqlx::Error::Protocol("invalid stack source team".into()))?,
            ),
            "user" => None,
            _ => return Ok(Default::default()),
        };
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_file!(
            "src/outbound/pg_github_pull_request_repo/stack_pr_ids.sql",
            github_keys,
            source.id,
            team_id,
            source.auth_entity,
            viewer.as_ref(),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.github_key, row.id))
            .collect())
    }
}

fn git_ref(name: Option<String>, sha: Option<String>) -> Option<GitRef> {
    (name.is_some() || sha.is_some()).then_some(GitRef { name, sha })
}

fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T, sqlx::Error> {
    serde_json::from_value(value).map_err(|error| sqlx::Error::Decode(error.into()))
}
