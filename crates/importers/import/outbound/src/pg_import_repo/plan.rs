//! Postgres side of Notion workspace plans: staging a plan, the user's
//! sharing choices, and the team's claim on each object it writes.

use crate::pg_import_repo::map_sqlx_error;
use std::collections::HashMap;

use agent_session_core::model::AgentSessionId;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::{ImportEntityDbRow, PgImportRepo, decode_error_kind, run_status_strings};
use import_core::models::{
    ImportEntity, ImportSource, RunStatus, ScanCounts, TeamClaim, WrittenObject,
};
use import_core::ports::{
    HeldClaim, HeldWrite, ImportError, NotionPlanRepo, PlanRow, Result, ReviewedApproval,
    UnreviewableRun,
};
use std::str::FromStr;

pub(super) mod held;
#[cfg(test)]
mod test;

/// Attempts at a claim before giving up: a teammate claiming the same object
/// at the same moment makes an attempt fail on the team's unique index, and
/// the next attempt sees their claim.
const CLAIM_ATTEMPTS: u8 = 3;

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
}

/// A deadlock victim (40P01): the claim changed nothing and is retried.
fn is_deadlock(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| code == "40P01")
}

impl PgImportRepo {
    /// [`NotionPlanRepo::replace_plan`], and when `fence` is given only while
    /// the run is `running`, still marked as planned by its plan
    /// (`plan_summary`) and held by its attempt (`attempt_id`), checked under
    /// the run's row lock: `None` (nothing staged or dropped) once another
    /// plan or attempt took the run.
    pub(super) async fn stage_plan(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        fence: Option<(Uuid, import_core::ports::RunAttempt)>,
        rows: &[PlanRow],
    ) -> Result<Option<Vec<ImportEntity>>> {
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await
            .map_err(map_sqlx_error)?;
        // Locked until the plan is staged, so a review attached meanwhile
        // waits and then ties these rows too.
        let run = sqlx::query_scalar!(
            r#"
            SELECT review_id FROM import_run
            WHERE user_id = $1 AND source = $2 AND status = 'running'
              AND ($3::uuid IS NULL OR (plan_summary->>'plan' = $3::uuid::text
                                        AND attempt_id = $4))
            FOR UPDATE
            "#,
            user.as_ref(),
            source.as_ref(),
            fence.map(|(plan, _)| plan),
            fence.map(|(_, attempt)| attempt.0),
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        if fence.is_some() && run.is_none() {
            return Ok(None);
        }
        let review_id = run.flatten();
        // Keep ancestors of finished children as well as resumable writes.
        // OFFSET 0 keeps marker lookups correlated to these ledger rows;
        // otherwise PostgreSQL can hash every user's written markers.
        sqlx::query!(
            r#"
            WITH RECURSIVE retained AS (
                SELECT entity.id, entity.parent_id
                FROM import_entity AS entity
                WHERE entity.user_id = $1 AND entity.source = $2
                  AND (
                      (entity.status IN ('importing', 'imported') AND entity.parent_id IS NOT NULL)
                      OR EXISTS (
                          SELECT 1 FROM import_entity_written AS written
                          WHERE written.import_id = entity.id AND written.kind NOT IN ('task_notice', 'dependency_reviewed', 'dependency_included')
                          OFFSET 0
                      )
                  )
                UNION
                SELECT parent.id, parent.parent_id
                FROM import_entity AS parent
                JOIN retained AS child ON child.parent_id = parent.id
                WHERE parent.user_id = $1 AND parent.source = $2
            )
            DELETE FROM import_entity
            WHERE user_id = $1 AND source = $2 AND status = 'staged'
              AND metadata->'plan' IS NOT NULL
              AND id NOT IN (SELECT id FROM retained)
            "#,
            user.as_ref(),
            source.as_ref(),
        )
        .execute(&mut *transaction)
        .await.map_err(map_sqlx_error)?;

        let mut ids: HashMap<&str, Uuid> = HashMap::with_capacity(rows.len());
        let mut staged = Vec::with_capacity(rows.len());
        for row in rows {
            let parent_id = row
                .parent_foreign_id
                .as_deref()
                .and_then(|parent| ids.get(parent).copied());
            let inserted = sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                INSERT INTO import_entity
                    (user_id, source, kind, foreign_id, status, initiator, metadata, parent_id,
                     review_id, id)
                VALUES ($1, $2, $3, $4, 'staged', 'chat', $5, $6, $7, $8)
                ON CONFLICT (user_id, source, foreign_id) DO UPDATE
                SET kind = EXCLUDED.kind, metadata = EXCLUDED.metadata || jsonb_strip_nulls(jsonb_build_object(
                        'personalFolderId', import_entity.metadata -> 'personalFolderId',
                        'separateFolder', import_entity.metadata -> 'separateFolder')),
                    parent_id = EXCLUDED.parent_id, status = 'staged',
                    review_id = EXCLUDED.review_id, last_error = NULL, updated_at = NOW()
                WHERE import_entity.status IN ('staged', 'discarded')
                RETURNING id, user_id, team_id, source, kind, foreign_id, parent_id, review_id,
                          status, initiator, metadata, entity_id, entity_type, last_error,
                          waiting_on, created_at, updated_at
                "#,
                user.as_ref(),
                source.as_ref(),
                row.kind.as_ref(),
                row.foreign_id,
                row.metadata,
                parent_id,
                review_id,
                // Transaction timestamps tie; new IDs retain the input order.
                Uuid::now_v7(),
            )
            .fetch_optional(&mut *transaction)
            .await.map_err(map_sqlx_error)?;
            let id = match inserted {
                Some(inserted) => {
                    let entity = ImportEntity::try_from(inserted)?;
                    let id = entity.id;
                    staged.push(entity);
                    id
                }
                // Already importing or imported: children still hang under it.
                None => sqlx::query_scalar!(
                    r#"
                        SELECT id FROM import_entity
                        WHERE user_id = $1 AND source = $2 AND foreign_id = $3
                        "#,
                    user.as_ref(),
                    source.as_ref(),
                    row.foreign_id,
                )
                .fetch_one(&mut *transaction)
                .await
                .map_err(map_sqlx_error)?,
            };
            ids.insert(row.foreign_id.as_str(), id);
        }
        transaction.commit().await.map_err(map_sqlx_error)?;
        Ok(Some(staged))
    }
}

impl NotionPlanRepo for PgImportRepo {
    #[tracing::instrument(skip_all, fields(review_id = %review), err)]
    async fn dependency_ids(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
    ) -> Result<Vec<Uuid>> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        let ids = sqlx::query_scalar!(
            r#"SELECT id FROM import_entity
               WHERE review_id IS NOT NULL AND review_id = $2 AND user_id = $1 AND source = 'notion'
                 AND status = 'staged' AND kind = 'data_source'
                 AND metadata #> '{plan,dependencyOf}' <> '[]'::jsonb
               ORDER BY id"#,
            user.as_ref(),
            review,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(ids)
    }

    async fn require_replan(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        reason: &str,
    ) -> Result<bool> {
        self.defer_linked_object(user, import_id, reason).await
    }

    async fn clear_stale_link(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
    ) -> Result<bool> {
        self.clear_stale_team_link(user, import_id).await
    }

    async fn renew_deleted_copy<F, Fut>(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        entity_id: &str,
        reason: Option<&str>,
        fence: Option<import_core::ports::RunAttempt>,
        still_deleted: F,
    ) -> Result<bool>
    where
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = Result<bool>> + Send,
    {
        self.renew_deleted_target(user, import_id, entity_id, reason, fence, still_deleted)
            .await
    }

    #[tracing::instrument(skip(self, rows, user), fields(rows = rows.len()), err)]
    async fn replace_plan(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        rows: &[PlanRow],
    ) -> Result<Vec<ImportEntity>> {
        Ok(self
            .stage_plan(user, source, None, rows)
            .await?
            .unwrap_or_default())
    }

    #[tracing::instrument(skip(self, rows, user), fields(rows = rows.len()), err)]
    async fn update_plan_rows(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        rows: &[PlanRow],
    ) -> Result<u64> {
        if rows.is_empty() {
            return Ok(0);
        }
        let foreign_ids: Vec<String> = rows.iter().map(|row| row.foreign_id.clone()).collect();
        let metadata: Vec<serde_json::Value> =
            rows.iter().map(|row| row.metadata.clone()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE import_entity AS entity
            SET metadata = decided.metadata || jsonb_strip_nulls(jsonb_build_object(
                        'personalFolderId', entity.metadata -> 'personalFolderId',
                        'separateFolder', entity.metadata -> 'separateFolder')), updated_at = NOW()
            FROM UNNEST($3::text[], $4::jsonb[]) AS decided(foreign_id, metadata)
            JOIN LATERAL (
                SELECT candidate.id FROM import_entity AS candidate
                WHERE candidate.user_id = $1 AND candidate.source = $2
                  AND candidate.foreign_id = decided.foreign_id
                OFFSET 0
            ) AS target ON true
            WHERE entity.id = target.id AND (SELECT entity.user_id OFFSET 0) = $1
              AND entity.source = $2
              AND entity.status = 'staged' AND entity.metadata->'plan' IS NOT NULL
            "#,
            user.as_ref(),
            source.as_ref(),
            &foreign_ids,
            &metadata,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn attach_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
        session_id: AgentSessionId,
    ) -> Result<u64> {
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        // First, so a plan being staged right now finishes before the rows
        // are tied (it holds the run), or stages them with this review. Only a
        // planning or ready run can take a review; anything else is refused
        // so the card never shows a plan nobody can approve.
        let run = sqlx::query!(
            r#"
            SELECT status::text AS "status!", error_kind, review_id
            FROM import_run
            WHERE user_id = $1 AND source = $2
            FOR UPDATE
            "#,
            user.as_ref(),
            source.as_ref(),
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?
        .ok_or(UnreviewableRun::Missing)?;
        let status = RunStatus::from_str(&run.status)
            .map_err(|_| anyhow::anyhow!("unknown run status: {}", run.status))?;
        let error_kind = decode_error_kind(run.error_kind);
        if let Some(refusal) = UnreviewableRun::of(status, error_kind) {
            return Err(refusal.into());
        }
        // The first review presenting a plan holds it; another would show it
        // with none of its rows and could never approve it.
        if run.review_id.is_some_and(|holder| holder != review_id) {
            return Err(UnreviewableRun::PresentedElsewhere.into());
        }
        sqlx::query!(
            r#"
            UPDATE import_run
            SET review_id = COALESCE(review_id, $3),
                review_session_id = COALESCE(review_session_id, $4)
            WHERE user_id = $1 AND source = $2 AND status IN ('running', 'ready')
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
            session_id.as_uuid(),
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        let result = sqlx::query!(
            r#"
            UPDATE import_entity
            SET review_id = $3, updated_at = NOW()
            WHERE user_id = $1 AND source = $2 AND status = 'staged'
              AND metadata->'plan' IS NOT NULL AND review_id IS NULL
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        transaction.commit().await.map_err(map_sqlx_error)?;
        Ok(result.rows_affected())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn release_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
    ) -> Result<()> {
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        // The run first, in the same order as attaching, so the two never
        // deadlock.
        sqlx::query!(
            r#"
            UPDATE import_run
            SET review_id = NULL, review_session_id = NULL
            WHERE user_id = $1 AND source = $2 AND review_id = $3
              AND status IN ('running', 'ready')
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        sqlx::query!(
            r#"
            UPDATE import_entity
            SET review_id = NULL, updated_at = NOW()
            WHERE review_id = $3 AND user_id = $1 AND source = $2 AND status = 'staged'
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        transaction.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn start_reviewed_write(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
    ) -> Result<RunStatus> {
        // The fence's connection goes back to the pool before the refusal
        // reads the run on another, so refusals never wait on each other.
        let fenced = {
            let mut connection = self.pool.acquire().await.map_err(map_sqlx_error)?;
            fence_reviewed_write(&mut connection, user, source, review_id).await?
        };
        match fenced {
            Some(from) => Ok(from),
            None => Err(self.write_refusal(user, source).await),
        }
    }

    #[tracing::instrument(
        skip(self, user, approval),
        fields(
            shared = approval.shared.len(),
            personal = approval.personal.len(),
            discard = approval.discard.len(),
            claim = approval.claim.len()
        ),
        err
    )]
    async fn approve_reviewed_write(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
        approval: &ReviewedApproval,
    ) -> Result<RunStatus> {
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await
            .map_err(map_sqlx_error)?;
        let Some(from) = fence_reviewed_write(&mut transaction, user, source, review_id).await?
        else {
            transaction.rollback().await.map_err(map_sqlx_error)?;
            return Err(self.write_refusal(user, source).await);
        };
        // A run whose rows alone name the review (presented before runs
        // recorded it) records it with the approval, so a write stopped
        // before its job is saved resumes from these committed claims. Only
        // here: Notion's standalone fence precedes its saved choices, so its
        // adopted run must still be given up.
        sqlx::query!(
            r#"
            UPDATE import_run SET review_id = $3
            WHERE user_id = $1 AND source = $2 AND review_id IS NULL
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        // Only this review's staged rows: a row another plan took, or one
        // already written, is not this approval's to change.
        sqlx::query!(
            r#"
            UPDATE import_entity
            SET metadata = jsonb_set(metadata, '{plan,shared}', to_jsonb(id = ANY($4::uuid[]))),
                updated_at = NOW()
            WHERE user_id = $1 AND source = $2 AND review_id = $3 AND status = 'staged'
              AND metadata->'plan' IS NOT NULL
              AND (id = ANY($4::uuid[]) OR id = ANY($5::uuid[]))
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
            &approval.shared,
            &approval.personal,
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        sqlx::query!(
            r#"
            UPDATE import_entity
            SET status = 'discarded', updated_at = NOW()
            WHERE user_id = $1 AND source = $2 AND review_id = $3 AND status = 'staged'
              AND id = ANY($4::uuid[])
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
            &approval.discard,
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        // Team claims are taken per object while writing, so one failed
        // claimant does not hold up unrelated rows.
        sqlx::query!(
            r#"
            UPDATE import_entity
            SET status = 'importing', last_error = NULL, waiting_on = NULL, team_id = NULL,
                updated_at = NOW()
            WHERE user_id = $1 AND source = $2 AND review_id = $3 AND status = 'staged'
              AND id = ANY($4::uuid[])
            "#,
            user.as_ref(),
            source.as_ref(),
            review_id,
            &approval.claim,
        )
        .execute(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        transaction.commit().await.map_err(map_sqlx_error)?;
        Ok(from)
    }

    #[tracing::instrument(skip(self, user, error), err)]
    async fn transition_run(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        from: &[RunStatus],
        to: RunStatus,
        error: Option<&str>,
    ) -> Result<bool> {
        let from = run_status_strings(from);
        let result = sqlx::query!(
            r#"
            UPDATE import_run
            SET status = $3::text::import_run_status, error = $4, error_kind = NULL,
                updated_at = NOW(),
                lease_owner = NULL, lease_expires_at = NULL
            WHERE user_id = $1 AND source = $2 AND status::text = ANY($5::text[])
            "#,
            user.as_ref(),
            source.as_ref(),
            to.as_ref(),
            error,
            &from,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(skip(self, user), fields(pages = scanned.pages, data_sources = scanned.data_sources), err)]
    async fn record_scan(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        scanned: ScanCounts,
        fence: Option<import_core::ports::RunAttempt>,
    ) -> Result<bool> {
        let pages = i32::try_from(scanned.pages).unwrap_or(i32::MAX);
        let data_sources = i32::try_from(scanned.data_sources).unwrap_or(i32::MAX);
        let result = sqlx::query!(
            r#"
            UPDATE import_run
            SET scanned_pages = $3, scanned_data_sources = $4
            WHERE user_id = $1 AND source = $2 AND status = 'running'
              AND ($5::uuid IS NULL OR attempt_id = $5)
            "#,
            user.as_ref(),
            source.as_ref(),
            pages,
            data_sources,
            fence.map(|fence| fence.0),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(skip(self, user, warnings), fields(warnings = warnings.len()), err)]
    async fn set_plan_warnings(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        warnings: &[String],
    ) -> Result<bool> {
        let result = sqlx::query!(
            r#"
            UPDATE import_run
            SET plan_warnings = $3
            WHERE user_id = $1 AND source = $2 AND status = 'running'
            "#,
            user.as_ref(),
            source.as_ref(),
            serde_json::to_value(warnings)?,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(skip(self, foreign_ids, user), fields(objects = foreign_ids.len()), err)]
    async fn team_copies(
        &self,
        user: &MacroUserIdStr<'static>,
        foreign_ids: &[String],
    ) -> Result<Vec<ImportEntity>> {
        // Google Drive imports are personal: nothing is shared with the team to link.
        if foreign_ids.is_empty()
            || matches!(
                self.workspace_source,
                ImportSource::Slack | ImportSource::GoogleDrive
            )
        {
            return Ok(Vec::new());
        }
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await
            .map_err(map_sqlx_error)?;
        // Spell out each partial-index predicate: PostgreSQL 14 cannot
        // infer a source-specific index from an unknown generic-plan bind.
        let rows = match self.workspace_source {
            ImportSource::Jira => sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                    SELECT id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                           initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                           updated_at
                    FROM import_entity
                    WHERE source = 'jira'
                      -- PG14 leading-key bound: 2,505 -> 11 buffers for two rows.
                      -- Proof log: https://github.com/macro-inc/macro/pull/11172#issuecomment-6967226786
                      AND source = ANY(ARRAY(SELECT 'jira'::text))
                      AND foreign_id = ANY($2::text[])
                      AND status IN ('importing', 'imported')
                      AND user_id <> $1
                      AND team_id IS NOT NULL
                      AND team_id = (SELECT team_id FROM team_user WHERE user_id = $1)
                "#,
                user.as_ref(), foreign_ids,
            ).fetch_all(&mut *transaction).await.map_err(map_sqlx_error)?,
            ImportSource::Hubspot => sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                    SELECT id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                           initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                           updated_at
                    FROM import_entity
                    WHERE source = 'hubspot'
                      -- Same leading-key bound as Jira, over the HubSpot team index.
                      AND source = ANY(ARRAY(SELECT 'hubspot'::text))
                      AND foreign_id = ANY($2::text[])
                      AND status IN ('importing', 'imported')
                      AND user_id <> $1
                      AND team_id IS NOT NULL
                      AND team_id = (SELECT team_id FROM team_user WHERE user_id = $1)
                "#,
                user.as_ref(), foreign_ids,
            ).fetch_all(&mut *transaction).await.map_err(map_sqlx_error)?,
            ImportSource::Attio => sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                    SELECT id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                           initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                           updated_at
                    FROM import_entity
                    WHERE source = 'attio'
                      -- Same leading-key bound as Jira, over the Attio team index.
                      AND source = ANY(ARRAY(SELECT 'attio'::text))
                      AND foreign_id = ANY($2::text[])
                      AND status IN ('importing', 'imported')
                      AND user_id <> $1
                      AND team_id IS NOT NULL
                      AND team_id = (SELECT team_id FROM team_user WHERE user_id = $1)
                "#,
                user.as_ref(), foreign_ids,
            ).fetch_all(&mut *transaction).await.map_err(map_sqlx_error)?,
            ImportSource::Asana => sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                    SELECT id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                           initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                           updated_at
                    FROM import_entity
                    WHERE source = 'asana'
                      -- Same leading-key bound as Jira, over the Asana team index.
                      AND source = ANY(ARRAY(SELECT 'asana'::text))
                      AND foreign_id = ANY($2::text[])
                      AND status IN ('importing', 'imported')
                      AND user_id <> $1
                      AND team_id IS NOT NULL
                      AND team_id = (SELECT team_id FROM team_user WHERE user_id = $1)
                "#,
                user.as_ref(), foreign_ids,
            ).fetch_all(&mut *transaction).await.map_err(map_sqlx_error)?,
            ImportSource::Clickup => sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                    SELECT id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                           initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                           updated_at
                    FROM import_entity
                    WHERE source = 'clickup'
                      -- Same leading-key bound as Jira, over the ClickUp team index.
                      AND source = ANY(ARRAY(SELECT 'clickup'::text))
                      AND foreign_id = ANY($2::text[])
                      AND status IN ('importing', 'imported')
                      AND user_id <> $1
                      AND team_id IS NOT NULL
                      AND team_id = (SELECT team_id FROM team_user WHERE user_id = $1)
                "#,
                user.as_ref(), foreign_ids,
            ).fetch_all(&mut *transaction).await.map_err(map_sqlx_error)?,
            ImportSource::Notion | ImportSource::Linear => sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                    SELECT id, user_id, team_id, source, kind, foreign_id, parent_id, review_id, status,
                           initiator, metadata, entity_id, entity_type, last_error, waiting_on, created_at,
                           updated_at
                    FROM import_entity
                    WHERE source = $3 AND source IN ('notion', 'linear') AND foreign_id = ANY($2::text[])
                      AND status IN ('importing', 'imported')
                      AND user_id <> $1
                      AND team_id IS NOT NULL
                      AND team_id = (SELECT team_id FROM team_user WHERE user_id = $1)
                "#,
                user.as_ref(), foreign_ids, self.workspace_source.as_ref(),
            ).fetch_all(&mut *transaction).await.map_err(map_sqlx_error)?,
            ImportSource::Slack | ImportSource::GoogleDrive => return Ok(Vec::new()),
        };
        transaction.commit().await.map_err(map_sqlx_error)?;
        rows.into_iter().map(ImportEntity::try_from).collect()
    }

    #[tracing::instrument(skip(self, shared, personal, user), fields(shared = shared.len(), personal = personal.len()), err)]
    async fn set_plan_sharing(
        &self,
        user: &MacroUserIdStr<'static>,
        shared: &[Uuid],
        personal: &[Uuid],
    ) -> Result<u64> {
        if shared.is_empty() && personal.is_empty() {
            return Ok(0);
        }
        let result = sqlx::query!(
            r#"
            UPDATE import_entity
            SET metadata = jsonb_set(metadata, '{plan,shared}', to_jsonb(id = ANY($2::uuid[]))),
                updated_at = NOW()
            WHERE user_id = $1 AND status = 'staged' AND metadata->'plan' IS NOT NULL
              AND (id = ANY($2::uuid[]) OR id = ANY($3::uuid[]))
            "#,
            user.as_ref(),
            shared,
            personal,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected())
    }

    #[tracing::instrument(skip(self, ids, shared, user), fields(rows = ids.len(), shared = shared.len()), err)]
    async fn claim_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        ids: &[Uuid],
        shared: &[Uuid],
        team_id: Option<Uuid>,
    ) -> Result<Vec<ImportEntity>> {
        Ok(self
            .claim_rows(user, None, ids, shared, team_id)
            .await?
            .unwrap_or_default())
    }

    #[tracing::instrument(skip(self, user, ids, shared), fields(rows = ids.len()), err)]
    async fn claim_reviewed(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
        ids: &[Uuid],
        shared: &[Uuid],
        team_id: Option<Uuid>,
    ) -> Result<Option<Vec<ImportEntity>>> {
        self.claim_rows(user, Some((source, review_id)), ids, shared, team_id)
            .await
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn claim_team_object(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        team_id: Uuid,
        claim: bool,
    ) -> Result<TeamClaim> {
        let mut attempt = 1;
        loop {
            match self
                .try_claim_team_object(user, import_id, team_id, claim)
                .await
            {
                Ok(outcome) => return Ok(outcome),
                Err(error) if is_unique_violation(&error) && attempt < CLAIM_ATTEMPTS => {
                    tracing::info!(
                        attempt,
                        "a teammate claimed the same notion object; checking again"
                    );
                    attempt += 1;
                }
                Err(error) if is_deadlock(&error) && attempt < CLAIM_ATTEMPTS => {
                    tracing::info!(attempt, "a claim lost a deadlock; checking again");
                    attempt += 1;
                }
                // A lock or statement timeout, or the last deadlock, is
                // LedgerBusy.
                Err(error) => return Err(held::bounded(error)),
            }
        }
    }

    #[tracing::instrument(skip(self, user, object), fields(import_id = %object.import_id), err)]
    async fn record_held_written(
        &self,
        user: &MacroUserIdStr<'static>,
        object: &WrittenObject,
        held: HeldClaim,
    ) -> Result<HeldWrite<()>> {
        self.record_held(user, object, held).await
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn mark_held_imported(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        entity_id: &str,
        entity_type: &str,
        held: HeldClaim,
    ) -> Result<HeldWrite<import_core::ports::HeldFinish>> {
        self.finish_importing(user, id, entity_id, entity_type, held.team, Some(held))
            .await
    }

    #[tracing::instrument(skip(self, user, error), err)]
    async fn fail_held(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        error: &str,
        lease: import_core::ports::RunLease,
    ) -> Result<HeldWrite<()>> {
        self.fail_importing(user, id, error, Some(lease)).await
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn wait_on(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        holder: Uuid,
    ) -> Result<bool> {
        // Bounded like a fenced write: a holder row held past the bound is
        // LedgerBusy, which the claim retries.
        let mut transaction = held::begin_held(&self.pool, true)
            .await
            .map_err(held::bounded)?;
        // The waiting row first, then its holder: the order a claim and a
        // held finish or failure (which lock waiters before the holder) take.
        let own = sqlx::query_scalar!(
            r#"
            SELECT id FROM import_entity
            WHERE user_id = $1 AND id = $2 AND status = 'importing'
            FOR UPDATE
            "#,
            user.as_ref(),
            import_id,
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(held::bounded)?;
        if own.is_none() {
            return Ok(false);
        }
        // Holding the holder's row keeps it from being imported or released
        // until this row is waiting, so whichever comes second sees the other.
        let writing = sqlx::query_scalar!(
            r#"
            SELECT id FROM import_entity
            WHERE id = $1 AND status = 'importing' AND team_id IS NOT NULL
            FOR SHARE
            "#,
            holder,
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(held::bounded)?;
        if writing.is_none() {
            return Ok(false);
        }
        let result = sqlx::query!(
            r#"
            UPDATE import_entity SET waiting_on = $3, updated_at = NOW()
            WHERE user_id = $1 AND id = $2 AND status = 'importing'
            "#,
            user.as_ref(),
            import_id,
            holder,
        )
        .execute(&mut *transaction)
        .await
        .map_err(held::bounded)?;
        transaction.commit().await.map_err(held::bounded)?;
        Ok(result.rows_affected() > 0)
    }
}

impl PgImportRepo {
    /// [`NotionPlanRepo::claim_importing`], and with `reviewed` (the run's
    /// source and review) [`NotionPlanRepo::claim_reviewed`]: the run first,
    /// then the rows, the order a cancel takes them in.
    async fn claim_rows(
        &self,
        user: &MacroUserIdStr<'static>,
        reviewed: Option<(ImportSource, Uuid)>,
        ids: &[Uuid],
        shared: &[Uuid],
        team_id: Option<Uuid>,
    ) -> Result<Option<Vec<ImportEntity>>> {
        let mut attempt = 1;
        let rows = loop {
            // The reviewed claim holds the run while it waits on the rows,
            // so it is bounded like a fenced write: renewal, release and a
            // cancel wait for it.
            let mut transaction = held::begin_held(&self.pool, reviewed.is_some())
                .await
                .map_err(held::bounded)?;
            if let Some((source, review_id)) = reviewed {
                let writing = sqlx::query_scalar!(
                    r#"
                    SELECT 1 AS "writing!" FROM import_run
                    WHERE user_id = $1 AND source = $2 AND status = 'importing'
                      AND review_id = $3
                    FOR SHARE
                    "#,
                    user.as_ref(),
                    source.as_ref(),
                    review_id,
                )
                .fetch_optional(&mut *transaction)
                .await
                .map_err(held::bounded)?;
                if writing.is_none() {
                    return Ok(None);
                }
            }
            if ids.is_empty() {
                return Ok(Some(Vec::new()));
            }
            let claimed = sqlx::query_as!(
                ImportEntityDbRow,
                r#"
                UPDATE import_entity AS mine
                SET status = 'importing', last_error = NULL, waiting_on = NULL, updated_at = NOW(),
                    team_id = CASE
                        WHEN $4::uuid IS NOT NULL AND mine.id = ANY($3::uuid[]) AND NOT EXISTS (
                            SELECT 1 FROM import_entity AS other
                            WHERE other.source = mine.source AND other.team_id = $4
                              AND other.foreign_id = mine.foreign_id
                              AND other.status IN ('importing', 'imported')
                              AND other.id <> mine.id
                        ) THEN $4
                        ELSE NULL
                    END
                WHERE mine.user_id = $1 AND mine.id = ANY($2::uuid[]) AND mine.status = 'staged'
                RETURNING mine.id, mine.user_id, mine.team_id, mine.source, mine.kind,
                          mine.foreign_id, mine.parent_id, mine.review_id, mine.status,
                          mine.initiator, mine.metadata, mine.entity_id, mine.entity_type,
                          mine.last_error, mine.waiting_on, mine.created_at, mine.updated_at
                "#,
                user.as_ref(),
                ids,
                shared,
                team_id,
            )
            .fetch_all(&mut *transaction)
            .await;
            match claimed {
                Ok(rows) => {
                    transaction.commit().await.map_err(held::bounded)?;
                    break rows;
                }
                Err(error) if is_unique_violation(&error) && attempt < CLAIM_ATTEMPTS => {
                    tracing::info!(
                        attempt,
                        "a teammate claimed the same notion object; claiming again"
                    );
                    attempt += 1;
                }
                // A lock or statement timeout, or a deadlock, is LedgerBusy.
                Err(error) => return Err(held::bounded(error)),
            }
        };
        rows.into_iter()
            .map(ImportEntity::try_from)
            .collect::<Result<Vec<_>>>()
            .map(Some)
    }

    /// One attempt at [`NotionPlanRepo::claim_team_object`], in one
    /// transaction holding the row and the team's current holder. Bounded
    /// like a fenced write, so a holder row another statement keeps locked
    /// stops one object, not the rest of the write.
    async fn try_claim_team_object(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        team_id: Uuid,
        claim: bool,
    ) -> sqlx::Result<TeamClaim> {
        let mut transaction = held::begin_held(&self.pool, true).await?;
        let Some(own) = sqlx::query!(
            r#"
            SELECT foreign_id, team_id FROM import_entity
            WHERE user_id = $1 AND id = $2 AND status = 'importing'
            FOR UPDATE
            "#,
            user.as_ref(),
            import_id,
        )
        .fetch_optional(&mut *transaction)
        .await?
        else {
            // Not being written any more (cancelled, settled): nothing to claim.
            return Ok(TeamClaim::Free);
        };
        if own.team_id == Some(team_id) {
            return Ok(TeamClaim::Held);
        }
        let holder = sqlx::query!(
            r#"
            SELECT holder.id, holder.status, holder.entity_id, holder.entity_type,
                   EXISTS (
                       SELECT 1 FROM import_run AS run
                       WHERE run.user_id = holder.user_id AND run.source = $4
                         AND run.status = 'importing' AND run.lease_expires_at > NOW()
                   ) AS "live!"
            FROM import_entity AS holder
            WHERE holder.source = $4 AND holder.team_id = $2 AND holder.foreign_id = $3
              AND holder.status IN ('importing', 'imported') AND holder.user_id <> $1
            FOR UPDATE OF holder
            "#,
            user.as_ref(),
            team_id,
            own.foreign_id,
            self.workspace_source.as_ref(),
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let outcome = match holder {
            Some(holder) if holder.status == "imported" => TeamClaim::Linked {
                entity_id: holder.entity_id.unwrap_or_default(),
                entity_type: holder.entity_type.unwrap_or_default(),
            },
            Some(holder) if holder.live => TeamClaim::Waiting { holder: holder.id },
            // The holder's import stopped: take its claim over, and its
            // waiters with it.
            Some(holder) if claim => {
                sqlx::query!(
                    "UPDATE import_entity SET team_id = NULL, updated_at = NOW() WHERE id = $1",
                    holder.id,
                )
                .execute(&mut *transaction)
                .await?;
                sqlx::query!(
                    r#"
                    UPDATE import_entity SET waiting_on = $2, updated_at = NOW()
                    WHERE waiting_on = $1 AND status = 'importing'
                    "#,
                    holder.id,
                    import_id,
                )
                .execute(&mut *transaction)
                .await?;
                claim_own(&mut transaction, import_id, team_id).await?;
                TeamClaim::Held
            }
            None if claim => {
                claim_own(&mut transaction, import_id, team_id).await?;
                TeamClaim::Held
            }
            Some(_) | None => TeamClaim::Free,
        };
        transaction.commit().await?;
        Ok(outcome)
    }
}

async fn claim_own(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    import_id: Uuid,
    team_id: Uuid,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE import_entity SET team_id = $2, updated_at = NOW() WHERE id = $1",
        import_id,
        team_id,
    )
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

/// Move the run to `importing` for `review_id` when that review may start
/// its write (see `NotionPlanRepo::start_reviewed_write`). Returns the status
/// the write started from, or `None` when nothing moved.
async fn fence_reviewed_write(
    connection: &mut sqlx::PgConnection,
    user: &MacroUserIdStr<'static>,
    source: ImportSource,
    review_id: Uuid,
) -> Result<Option<RunStatus>> {
    // `prior` is the row as it was before this statement, which says
    // whether the write started from a ready plan or a failed write.
    let started = sqlx::query_scalar!(
        r#"
        UPDATE import_run AS run
        SET status = 'importing', error = NULL, error_kind = NULL, updated_at = NOW(),
            lease_owner = NULL, lease_expires_at = NULL, adoptions = 0, attempt_id = NULL,
            write_review_id = $3
        FROM import_run AS prior
        WHERE prior.user_id = run.user_id AND prior.source = run.source
          AND run.user_id = $1 AND run.source = $2
          AND ((run.status = 'ready'
                AND (run.review_id = $3
                     OR (run.review_id IS NULL AND EXISTS (
                         SELECT 1 FROM import_entity AS entity
                         WHERE entity.review_id = $3 AND entity.user_id = $1
                           AND entity.source = $2 AND entity.status = 'staged'
                     ))))
               -- A failed write, retried by the review it admitted, once
               -- no earlier writer can still hold the run.
               OR (run.status = 'failed' AND run.write_review_id = $3
                   AND (run.lease_expires_at IS NULL OR run.lease_expires_at < NOW())))
        RETURNING prior.status::text AS "status!"
        "#,
        user.as_ref(),
        source.as_ref(),
        review_id,
    )
    .fetch_optional(&mut *connection)
    .await
    .map_err(map_sqlx_error)?;
    started
        .map(|from| {
            RunStatus::from_str(&from)
                .map_err(|_| anyhow::anyhow!("unknown run status: {from}").into())
        })
        .transpose()
}

impl PgImportRepo {
    /// Why the run refused to start a write, from the run as it is now.
    async fn write_refusal(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
    ) -> ImportError {
        let explain = async {
            let run = sqlx::query!(
                r#"SELECT status::text AS "status!", error_kind FROM import_run WHERE user_id = $1 AND source = $2"#,
                user.as_ref(),
                source.as_ref(),
            )
            .fetch_optional(&self.pool)
            .await.map_err(map_sqlx_error)?
            .ok_or(UnreviewableRun::Missing)?;
            let status = RunStatus::from_str(&run.status)
                .map_err(|_| anyhow::anyhow!("unknown run status: {}", run.status))?;
            let error_kind = decode_error_kind(run.error_kind);
            let refusal = match status {
                RunStatus::Running => UnreviewableRun::StillPlanning,
                RunStatus::Ready => UnreviewableRun::PresentedElsewhere,
                RunStatus::Failed
                | RunStatus::Importing
                | RunStatus::Completed
                | RunStatus::Dismissed => UnreviewableRun::of(status, error_kind)
                    .ok_or_else(|| anyhow::anyhow!("a {} run refused a write", run.status))?,
            };
            Ok::<ImportError, ImportError>(refusal.into())
        };
        match explain.await {
            Ok(refusal) | Err(refusal) => refusal,
        }
    }
}
