//! Postgres side of resumable Notion workspace imports: the lease on the
//! user's run, and what a write already created.

use crate::pg_import_repo::map_sqlx_error;
use std::str::FromStr;
use std::time::Duration;

use agent_session_core::error::AgentSessionError;
use agent_session_core::model::AgentSessionId;
use agent_session_core::notifications::PendingNotification;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;
use {import_notion_core::model::ImportScope, import_notion_core::model::NotionId};

use super::plan::held::{begin_held, bounded};
use super::{PgImportRepo, run_status_strings};
use documents_outbound::import_copies;
use import_core::models::{
    AdoptedRun, CancelledRun, ImportEntity, ImportSource, NotionJob, NotionSharing, ReviewedRun,
    RunErrorKind, RunReview, RunStatus, WrittenKind, WrittenObject,
};

use import_core::ports::{
    CopyFingerprint, DriveCopy, DriveReservation, DriveRowFailure, ImportError, NotionRunRepo,
    Result, RunAttempt, RunLease, StaleCopy, StaleCopyOutcome, WrittenObjects,
};

mod outage;

#[cfg(test)]
mod test;

fn seconds(duration: Duration) -> f64 {
    duration.as_secs_f64()
}

struct WrittenDbRow {
    import_id: Uuid,
    kind: String,
    object: String,
    macro_id: Uuid,
}

impl TryFrom<WrittenDbRow> for WrittenObject {
    type Error = ImportError;

    fn try_from(row: WrittenDbRow) -> Result<Self> {
        Ok(Self {
            import_id: row.import_id,
            kind: WrittenKind::from_str(&row.kind).unwrap_or(WrittenKind::Unsupported),
            object: row.object,
            macro_id: row.macro_id,
        })
    }
}

impl NotionRunRepo for PgImportRepo {
    fn for_source(&self, source: ImportSource) -> Self {
        Self {
            workspace_source: source,
            ..self.clone()
        }
    }

    #[tracing::instrument(skip(self, job, user), err)]
    async fn take_run(
        &self,
        user: &MacroUserIdStr<'static>,
        owner: Uuid,
        lease: Duration,
        job: &NotionJob,
    ) -> Result<Option<RunLease>> {
        let (scope, sharing, review_id) = match job {
            NotionJob::Plan { scope, sharing } => (
                Some(serde_json::to_value(scope)?),
                Some(sharing.as_ref()),
                None,
            ),
            NotionJob::TrackerPlan { sharing } => (
                Some(serde_json::json!({"tracker":true})),
                Some(sharing.as_ref()),
                None,
            ),
            NotionJob::Write { review_id } => (None, None, Some(*review_id)),
        };
        let taken = sqlx::query!(
            r#"
            UPDATE import_run
            SET lease_owner = $2,
                lease_expires_at = NOW() + ($3::double precision * interval '1 second'),
                scope = $4, review_id = $5, sharing = $6, updated_at = NOW(),
                attempt_id = gen_random_uuid()
            WHERE user_id = $1 AND source = $7 AND status IN ('running', 'importing')
              AND lease_owner IS NULL AND lease_expires_at IS NULL
            RETURNING adoptions, attempt_id AS "attempt_id!"
            "#,
            user.as_ref(),
            owner,
            seconds(lease),
            scope,
            review_id,
            sharing,
            self.workspace_source.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(taken.map(|taken| RunLease {
            owner,
            epoch: taken.adoptions,
            review: review_id,
            attempt: taken.attempt_id,
        }))
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn renew_lease(
        &self,
        user: &MacroUserIdStr<'static>,
        held: RunLease,
        lease: Duration,
    ) -> Result<bool> {
        let result = sqlx::query!(
            r#"
            UPDATE import_run
            SET lease_expires_at = NOW() + ($3::double precision * interval '1 second'),
                updated_at = NOW()
            WHERE user_id = $1 AND source = $4 AND status IN ('running', 'importing')
              AND lease_owner = $2 AND adoptions = $5
              AND ($6::uuid IS NULL OR review_id = $6)
            "#,
            user.as_ref(),
            held.owner,
            seconds(lease),
            self.workspace_source.as_ref(),
            held.epoch,
            held.review,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn release_lease(&self, user: &MacroUserIdStr<'static>, held: RunLease) -> Result<bool> {
        // Lapsed as of now, so the next adopter takes it straight away.
        let result = sqlx::query!(
            r#"
            UPDATE import_run
            SET lease_owner = NULL, lease_expires_at = NOW()
            WHERE user_id = $1 AND source = $3 AND lease_owner = $2 AND adoptions = $4
              AND ($5::uuid IS NULL OR review_id = $5)
            "#,
            user.as_ref(),
            held.owner,
            self.workspace_source.as_ref(),
            held.epoch,
            held.review,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn adopt_stalled_runs(
        &self,
        user: Option<&MacroUserIdStr<'static>>,
        owner: Uuid,
        lease: Duration,
        stale_after: Duration,
        limit: u16,
    ) -> Result<Vec<AdoptedRun>> {
        let rows = sqlx::query!(
            r#"
            WITH stalled AS (
                SELECT user_id FROM import_run
                WHERE source = $6 AND status IN ('running', 'importing')
                  AND ($1::text IS NULL OR user_id = $1)
                  AND (lease_expires_at < NOW()
                       OR (lease_expires_at IS NULL
                           AND updated_at < NOW() - ($4::double precision * interval '1 second')))
                ORDER BY updated_at
                LIMIT $5
                FOR UPDATE SKIP LOCKED
            )
            UPDATE import_run AS run
            SET lease_owner = $2,
                lease_expires_at = NOW() + ($3::double precision * interval '1 second'),
                adoptions = run.adoptions + 1,
                attempt_id = gen_random_uuid(),
                updated_at = NOW()
            FROM stalled
            WHERE run.user_id = stalled.user_id AND run.source = $6
            RETURNING run.user_id, run.status::text AS "status!", run.scope, run.sharing,
                      run.review_id,
                      run.adoptions, run.attempt_id AS "attempt_id!"
            "#,
            user.map(|user| user.as_ref().to_string()) as Option<String>,
            owner,
            seconds(lease),
            seconds(stale_after),
            i64::from(limit),
            self.workspace_source.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        let mut adopted = Vec::with_capacity(rows.len());
        for row in rows {
            let user = MacroUserIdStr::parse_from_str(&row.user_id)
                .map_err(|error| anyhow::anyhow!("unparseable import run user: {error:?}"))?
                .into_owned();
            let status = RunStatus::from_str(&row.status)
                .map_err(|_| anyhow::anyhow!("unknown run status: {}", row.status))?;
            let job = match (status, row.scope, row.sharing, row.review_id) {
                (RunStatus::Running, Some(_), Some(sharing), _)
                    if self.workspace_source != ImportSource::Notion =>
                {
                    Some(NotionJob::TrackerPlan {
                        sharing: NotionSharing::from_str(&sharing)
                            .map_err(|_| anyhow::anyhow!("unknown import sharing: {sharing}"))?,
                    })
                }
                (RunStatus::Running, Some(scope), Some(sharing), _) => Some(NotionJob::Plan {
                    scope: serde_json::from_value::<ImportScope>(scope)?,
                    sharing: NotionSharing::from_str(&sharing)
                        .map_err(|_| anyhow::anyhow!("unknown notion sharing: {sharing}"))?,
                }),
                (RunStatus::Importing, _, _, Some(review_id)) => {
                    Some(NotionJob::Write { review_id })
                }
                _ => None,
            };
            adopted.push(AdoptedRun {
                user,
                status,
                job,
                adoptions: u16::try_from(row.adoptions).unwrap_or(0),
                lease: RunLease {
                    owner,
                    epoch: row.adoptions,
                    // A write is fenced on its review; a plan is presented
                    // while it runs.
                    review: row.review_id.filter(|_| status == RunStatus::Importing),
                    attempt: row.attempt_id,
                },
            });
        }
        Ok(adopted)
    }

    #[tracing::instrument(skip(self, event, user), fields(notified = tracing::field::Empty), err)]
    async fn transition_reviewed_run<Event>(
        &self,
        user: &MacroUserIdStr<'static>,
        from: &[RunStatus],
        to: RunStatus,
        error: Option<&str>,
        error_kind: Option<RunErrorKind>,
        held: Option<RunLease>,
        event: Event,
    ) -> Result<Option<ReviewedRun>>
    where
        Event: FnOnce(&ReviewedRun) -> Option<PendingNotification> + Send,
    {
        let from = run_status_strings(from);
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        let Some(row) = sqlx::query!(
            r#"
            UPDATE import_run
            SET status = CASE WHEN status = 'dismissed' THEN status
                              ELSE $2::text::import_run_status END,
                error = CASE WHEN status = 'dismissed' THEN error ELSE $3 END,
                error_kind = CASE WHEN status = 'dismissed' THEN error_kind ELSE $6 END,
                updated_at = NOW(), lease_owner = NULL, lease_expires_at = NULL
            WHERE user_id = $1 AND source = $5 AND status::text = ANY($4::text[])
              AND ($7::uuid IS NULL OR (lease_owner = $7 AND adoptions = $8
                                        AND ($9::uuid IS NULL OR review_id = $9)
                                        AND (status = 'dismissed' OR attempt_id = $10)))
            RETURNING status::text AS "status!", error, review_id, review_session_id
            "#,
            user.as_ref(),
            to.as_ref(),
            error,
            &from,
            self.workspace_source.as_ref(),
            error_kind.as_ref().map(|kind| kind.as_ref()),
            held.map(|held| held.owner),
            held.map(|held| held.epoch),
            held.and_then(|held| held.review),
            held.map(|held| held.attempt),
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?
        else {
            return Ok(None);
        };
        let run = ReviewedRun {
            status: RunStatus::from_str(&row.status)
                .map_err(|_| anyhow::anyhow!("unknown run status: {}", row.status))?,
            error: row.error,
            review: row
                .review_id
                .zip(row.review_session_id)
                .map(|(review_id, session_id)| RunReview {
                    review_id,
                    session_id: AgentSessionId::new_from_uuid(session_id),
                }),
        };
        let pending = event(&run);
        tracing::Span::current().record("notified", pending.is_some());
        if let (Some(pending), Some(notifications)) = (pending, &self.notifications) {
            notifications
                .produce(&mut *transaction, &pending)
                .await
                .map_err(|error| ImportError::Db(rootcause::report!(error).into_dynamic()))?;
        }
        transaction.commit().await.map_err(map_sqlx_error)?;
        Ok(Some(run))
    }

    #[tracing::instrument(skip(self, event, user), fields(attempts = tracing::field::Empty, released = tracing::field::Empty, notified = tracing::field::Empty), err)]
    async fn cancel_reviewed_run<Event>(
        &self,
        user: &MacroUserIdStr<'static>,
        event: Event,
    ) -> Result<Option<CancelledRun>>
    where
        Event: Fn(&ReviewedRun) -> Option<PendingNotification> + Send + Sync,
    {
        // Two cancels whose rows wait on each other's, or a cancel and a
        // claim taking over a lapsed write's row, can lock the same rows in
        // opposite orders. The deadlock's loser changed nothing and tries
        // again once the winner committed.
        let mut attempt = 1;
        loop {
            match self.try_cancel_reviewed_run(user, &event).await {
                Ok(cancelled) => {
                    tracing::Span::current().record("attempts", attempt);
                    return Ok(cancelled);
                }
                Err(CancelFailure::Deadlock) if attempt < CANCEL_ATTEMPTS => {
                    tracing::info!(attempt, "a cancel lost a deadlock; trying again");
                    attempt += 1;
                }
                Err(CancelFailure::Deadlock) => {
                    tracing::Span::current().record("attempts", attempt);
                    return Err(ImportError::LedgerBusy);
                }
                Err(CancelFailure::Failed(error)) => return Err(error),
            }
        }
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn root_folder(&self, user: &MacroUserIdStr<'static>) -> Result<Option<Uuid>> {
        let folder = sqlx::query_scalar!(
            r#"SELECT root_folder_id FROM import_run WHERE user_id = $1 AND source = $2"#,
            user.as_ref(),
            self.workspace_source.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(folder.flatten())
    }

    async fn personal_root_folder(&self, user: &MacroUserIdStr<'static>) -> Result<Option<Uuid>> {
        Ok(sqlx::query_scalar!(
            r#"
            SELECT personal_root_folder_id FROM import_run
            WHERE user_id = $1 AND source = $2
            "#,
            user.as_ref(),
            self.workspace_source.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?
        .flatten())
    }

    async fn set_personal_root_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> Result<()> {
        let updated = sqlx::query!(
            r#"
            UPDATE import_run
            SET personal_root_folder_id = $2, personal_folder_ids = '{}'::jsonb
            WHERE user_id = $1 AND source = $3
            "#,
            user.as_ref(),
            folder,
            self.workspace_source.as_ref(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        if updated.rows_affected() != 1 {
            return Err(anyhow::anyhow!("personal mirror import run is missing").into());
        }
        Ok(())
    }

    async fn personal_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        path: &[String],
    ) -> Result<Option<Uuid>> {
        let key = serde_json::to_string(path)?;
        let id = sqlx::query_scalar!(
            r#"
            SELECT personal_folder_ids ->> $3 AS folder FROM import_run
            WHERE user_id = $1 AND source = $2
            "#,
            user.as_ref(),
            self.workspace_source.as_ref(),
            key,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?
        .flatten();
        id.map(|id| {
            id.parse()
                .map_err(|error| anyhow::anyhow!("invalid personal folder id: {error}").into())
        })
        .transpose()
    }

    async fn set_personal_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        path: &[String],
        folder: Uuid,
    ) -> Result<()> {
        let key = serde_json::to_string(path)?;
        let updated = sqlx::query!(
            r#"
            UPDATE import_run
            SET personal_folder_ids = jsonb_set(
                COALESCE(personal_folder_ids, '{}'::jsonb), ARRAY[$3], to_jsonb($4::text)
            )
            WHERE user_id = $1 AND source = $2
            "#,
            user.as_ref(),
            self.workspace_source.as_ref(),
            key,
            folder.to_string(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        if updated.rows_affected() != 1 {
            return Err(anyhow::anyhow!("personal mirror import run is missing").into());
        }
        Ok(())
    }

    async fn set_shared_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        folder: Uuid,
    ) -> Result<()> {
        // Keep the source lookup on the item PK even with stale owner statistics.
        let updated = sqlx::query!(
            r#"
            INSERT INTO import_entity_written AS shared_folder (import_id, kind, object, macro_id)
            SELECT entity.id, 'folder', 'shared', $3
            FROM import_entity AS entity
            WHERE entity.id = $2 AND (SELECT entity.user_id OFFSET 0) = $1
            ON CONFLICT (import_id, kind, object) DO UPDATE SET macro_id = EXCLUDED.macro_id
            "#,
            user.as_ref(),
            import_id,
            folder,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        if updated.rows_affected() != 1 {
            return Err(
                anyhow::anyhow!("import item is missing or not owned by the caller").into(),
            );
        }
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn begin_plan_summary(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        held: RunLease,
        plan: Uuid,
    ) -> Result<bool> {
        let updated = sqlx::query!(
            r#"
            UPDATE import_run SET plan_summary = jsonb_build_object('plan', $4::uuid)
            WHERE user_id = $1 AND source = $2 AND status = 'running' AND lease_owner = $3
              AND attempt_id = $5
            "#,
            user.as_ref(),
            source.as_ref(),
            held.owner,
            plan,
            held.attempt,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(updated.rows_affected() == 1)
    }

    async fn set_inventory_summary(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        plan: Uuid,
        attempt: RunAttempt,
        summary: serde_json::Value,
    ) -> Result<bool> {
        let updated = sqlx::query!(
            r#"
            UPDATE import_run
            SET plan_summary = $4::jsonb || jsonb_build_object('plan', $3::uuid)
            WHERE user_id = $1 AND source = $2 AND status = 'running'
              AND plan_summary->>'plan' = $3::uuid::text AND attempt_id = $5
            "#,
            user.as_ref(),
            source.as_ref(),
            plan,
            summary,
            attempt.0,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(updated.rows_affected() == 1)
    }

    #[tracing::instrument(skip(self, user, rows), fields(rows = rows.len()), err)]
    async fn replace_drive_plan(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        plan: Uuid,
        attempt: RunAttempt,
        rows: &[import_core::ports::PlanRow],
    ) -> Result<Option<Vec<ImportEntity>>> {
        self.stage_plan(user, source, Some((plan, attempt)), rows)
            .await
    }

    async fn holds_attempt(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        attempt: RunAttempt,
    ) -> Result<bool> {
        Ok(sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM import_run
                WHERE user_id = $1 AND source = $2 AND status = 'importing' AND attempt_id = $3
            ) AS "held!"
            "#,
            user.as_ref(),
            source.as_ref(),
            attempt.0,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)?)
    }

    #[tracing::instrument(skip_all, fields(import_id = %row, document_id = %document, outcome = tracing::field::Empty), err)]
    async fn reserve_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        row: Uuid,
        generation: &str,
        document: Uuid,
        fingerprint: &CopyFingerprint,
        ours: bool,
    ) -> Result<DriveReservation> {
        let fingerprint = serde_json::to_value(fingerprint)?;
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let outcome = if !lock_attempt(&mut tx, user, attempt).await? {
            DriveReservation::Superseded
        } else if sqlx::query_scalar!(
            r#"
            SELECT id FROM import_entity
            WHERE id = $2 AND user_id = $1 AND status = 'importing'
            FOR UPDATE
            "#,
            user.as_ref(),
            row,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .is_none()
        {
            DriveReservation::NotImporting
        } else if ours {
            // This write's own reservation, filed again (a private twin):
            // the fingerprint follows the copy it now creates.
            sqlx::query!(
                r#"
                UPDATE import_entity_written SET fingerprint = $4
                WHERE import_id = $1 AND kind = 'document' AND object = $2 AND macro_id = $3
                "#,
                row,
                generation,
                document,
                fingerprint,
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
            DriveReservation::Reserved
        } else if sqlx::query_scalar!(
            r#"
            INSERT INTO import_entity_written (import_id, kind, object, macro_id, fingerprint)
            VALUES ($1, 'document', $2, $3, $4)
            ON CONFLICT DO NOTHING
            RETURNING import_id
            "#,
            row,
            generation,
            document,
            fingerprint,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .is_some()
        {
            DriveReservation::Reserved
        } else {
            DriveReservation::Taken
        };
        if outcome == DriveReservation::Reserved {
            // The run row is locked above: the reaper looks at this owner
            // again until no stale copy is left.
            sqlx::query!(
                "UPDATE import_run SET stale_sweep = TRUE WHERE user_id = $1 AND source = 'google_drive'",
                user.as_ref(),
            )
            .execute(&mut *tx)
            .await.map_err(map_sqlx_error)?;
            tx.commit().await.map_err(map_sqlx_error)?;
        }
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    #[tracing::instrument(skip_all, fields(import_id = %row, outcome = tracing::field::Empty), err)]
    async fn fail_drive_row(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        row: Uuid,
        error: &str,
    ) -> Result<DriveRowFailure> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        // Run first, then the ledger row: the same order as a publish.
        let outcome = if !lock_attempt(&mut tx, user, attempt).await? {
            DriveRowFailure::Superseded
        } else if super::fail_importing_in(&mut tx, user, row, error).await? {
            DriveRowFailure::Marked
        } else {
            DriveRowFailure::NotImporting
        };
        if outcome == DriveRowFailure::Marked {
            tx.commit().await.map_err(map_sqlx_error)?;
        }
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    #[tracing::instrument(skip_all, fields(import_id = %copy.row, document_id = %copy.document, publish = copy.publish, settled = tracing::field::Empty), err)]
    async fn publish_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        copy: &DriveCopy,
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let settled = self
            .publish_drive_copy_in(&mut tx, user, attempt, copy)
            .await?;
        if settled {
            tx.commit().await.map_err(map_sqlx_error)?;
        }
        tracing::Span::current().record("settled", settled);
        Ok(settled)
    }

    #[tracing::instrument(skip_all, fields(import_id = %row, document_id = %document, outcome = tracing::field::Empty), err)]
    async fn remove_superseded_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        row: Uuid,
        document: Uuid,
    ) -> Result<StaleCopyOutcome> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        if !lock_attempt(&mut tx, user, attempt).await? {
            return Ok(StaleCopyOutcome::Waiting);
        }
        let outcome = resolve_stale_copy_in(&mut tx, user, row, document).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    #[tracing::instrument(skip_all, fields(import_id = %row, document_id = %document, outcome = tracing::field::Empty), err)]
    async fn discard_stale_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        row: Uuid,
        document: Uuid,
    ) -> Result<StaleCopyOutcome> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let outcome = resolve_stale_copy_in(&mut tx, user, row, document).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    async fn finish_stale_sweep(&self, user: &MacroUserIdStr<'static>) -> Result<bool> {
        // Cleared only when no copy is left to resolve: no marker of the
        // owner's Drive rows keeps a fingerprint (in flight or stale).
        let cleared = sqlx::query!(
            r#"
            UPDATE import_run SET stale_sweep = NULL
            WHERE user_id = $1 AND source = 'google_drive' AND stale_sweep
              AND NOT EXISTS (
                  SELECT 1 FROM import_entity AS entity
                  JOIN import_entity_written AS written ON written.import_id = entity.id
                  WHERE entity.user_id = $1 AND entity.source = 'google_drive'
                    AND written.fingerprint IS NOT NULL
              )
            "#,
            user.as_ref(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(cleared.rows_affected() == 1)
    }

    async fn stale_drive_copies(
        &self,
        user: Option<&MacroUserIdStr<'static>>,
        limit: u16,
    ) -> Result<Vec<StaleCopy>> {
        // Only candidates a resolution decides, so a batch never fills with
        // copies that must wait: those reserved over an hour ago (removed,
        // kept, or never created), then recent ones whose copy exists, read
        // a page at a time (at most `STALE_PAGES`; past them, the recent
        // ones that must wait are decided once their hour is up).
        let user = user.map(|user| user.as_ref().to_string());
        let limit = usize::from(limit);
        let mut found = Vec::new();
        for candidate in stale_candidates(&self.pool, user.as_deref(), true, None, limit).await? {
            found.push(candidate.copy()?);
        }
        let mut after = None;
        for _ in 0..STALE_PAGES {
            if found.len() >= limit {
                break;
            }
            let page =
                stale_candidates(&self.pool, user.as_deref(), false, after.as_ref(), limit).await?;
            let Some(last) = page.last() else { break };
            after = Some(last.cursor());
            let ids: Vec<Uuid> = page.iter().map(|candidate| candidate.macro_id).collect();
            let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
            let live = import_copies::existing(&mut tx, &ids)
                .await
                .map_err(anyhow::Error::from)?;
            tx.commit().await.map_err(map_sqlx_error)?;
            let full = page.len() == limit;
            for candidate in page {
                if found.len() < limit && live.contains(&candidate.macro_id) {
                    found.push(candidate.copy()?);
                }
            }
            if !full {
                break;
            }
        }
        Ok(found)
    }

    async fn record_personal_relocation(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        folder: Uuid,
    ) -> Result<()> {
        // Fence the tuple's owner check so stale statistics cannot drive this
        // one-item update through the user's entire ledger instead of its PK.
        let updated = sqlx::query!(
            r#"
            UPDATE import_entity AS entity
            SET metadata = jsonb_set(entity.metadata, '{personalFolderId}', to_jsonb($3::text))
            WHERE entity.id = $1 AND (SELECT entity.user_id OFFSET 0) = $2
            "#,
            import_id,
            user.as_ref(),
            folder.to_string(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        if updated.rows_affected() != 1 {
            return Err(
                anyhow::anyhow!("import item is missing or not owned by the caller").into(),
            );
        }
        Ok(())
    }

    async fn record_separate_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        folder: Uuid,
        reason: import_core::ports::FolderSeparation,
    ) -> Result<()> {
        use import_core::ports::FolderSeparation;
        let visibility = match reason {
            FolderSeparation::PersonalFromShared => "personal",
            FolderSeparation::SharedFromPersonal | FolderSeparation::SharedAfterGrantRemoval => {
                "shared"
            }
        };
        let record =
            serde_json::json!({"visibility":visibility, "folderId":folder, "reason":reason});
        // Fence the tuple's owner check so stale statistics cannot drive this
        // one-item update through the user's entire ledger instead of its PK.
        let updated = sqlx::query!(
            r#"
            UPDATE import_entity AS entity
            SET metadata = jsonb_set(entity.metadata, '{separateFolder}', $3)
            WHERE entity.id = $1 AND (SELECT entity.user_id OFFSET 0) = $2
            "#,
            import_id,
            user.as_ref(),
            record,
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        if updated.rows_affected() != 1 {
            return Err(
                anyhow::anyhow!("import item is missing or not owned by the caller").into(),
            );
        }
        Ok(())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn set_root_folder(&self, user: &MacroUserIdStr<'static>, folder: Uuid) -> Result<()> {
        sqlx::query!(
            r#"UPDATE import_run SET root_folder_id = $2 WHERE user_id = $1 AND source = $3"#,
            user.as_ref(),
            folder,
            self.workspace_source.as_ref(),
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn settle_importing(&self, user: &MacroUserIdStr<'static>, reason: &str) -> Result<u64> {
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        let settled = sqlx::query_scalar!(
            r#"
            UPDATE import_entity AS mine
            SET status = 'staged', last_error = $2, team_id = NULL, waiting_on = NULL,
                updated_at = NOW()
            WHERE mine.user_id = $1 AND mine.source = $3 AND mine.status = 'importing'
              AND mine.metadata->'plan' IS NOT NULL
              AND NOT EXISTS (
                  SELECT 1 FROM import_run
                  WHERE user_id = $1 AND source = $3 AND status = 'importing'
              )
              AND NOT EXISTS (
                  SELECT 1 FROM import_entity AS holder
                  WHERE holder.id = mine.waiting_on AND holder.status = 'importing'
              )
            RETURNING mine.id
            "#,
            user.as_ref(),
            reason,
            self.workspace_source.as_ref(),
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(map_sqlx_error)?;
        super::release_waiters(
            &mut transaction,
            &settled,
            import_core::models::TEAMMATE_STOPPED,
        )
        .await
        .map_err(map_sqlx_error)?;
        transaction.commit().await.map_err(map_sqlx_error)?;
        Ok(u64::try_from(settled.len()).unwrap_or(u64::MAX))
    }
}

impl WrittenObjects for PgImportRepo {
    #[tracing::instrument(skip_all, fields(items = import_ids.len()), err)]
    async fn confirmed_notion_writes(
        &self,
        user: &MacroUserIdStr<'static>,
        import_ids: &[Uuid],
    ) -> Result<import_core::models::ConfirmedNotionWrites> {
        use import_core::models::ConfirmedNotionWrites;

        if import_ids.is_empty() {
            return Ok(ConfirmedNotionWrites::default());
        }
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        // Keep the owned PK lookup driven by the passed IDs even when the
        // custom plan knows the complete array is large.
        let counts = sqlx::query!(
            r#"
            SELECT COALESCE(sum(output.writes) FILTER (WHERE kinds.kind = 'document' AND owned.finished), 0)::bigint AS "documents!",
                COALESCE(sum(output.writes) FILTER (WHERE kinds.kind = 'database' AND owned.finished), 0)::bigint AS "databases!",
                COALESCE(sum(output.writes) FILTER (WHERE kinds.kind = 'row'), 0)::bigint AS "database_rows!",
                COALESCE(sum(output.writes) FILTER (WHERE kinds.kind = 'row' AND NOT owned.finished), 0)::bigint AS "partial_database_rows!",
                COALESCE(sum(output.writes) FILTER (WHERE kinds.kind = 'tasks_folder' AND owned.finished), 0)::bigint AS "task_lists!",
                COALESCE(sum(output.writes) FILTER (WHERE kinds.kind = 'task'), 0)::bigint AS "tasks!",
                COALESCE(sum(output.writes) FILTER (WHERE kinds.kind = 'task' AND NOT owned.finished), 0)::bigint AS "partial_tasks!"
            FROM unnest($2::uuid[]) AS wanted(id)
            CROSS JOIN LATERAL (
                SELECT entity.id, entity.status = 'imported' AS finished
                FROM import_entity AS entity
                WHERE entity.id = wanted.id AND entity.user_id = $1
                  AND entity.source = 'notion' AND entity.status <> 'discarded'
                OFFSET 0
            ) AS owned
            CROSS JOIN (
                VALUES ('document', $3::text), ('database', $4::text), ('row', $5::text),
                    ('tasks_folder', $6::text), ('task', $7::text)
            ) AS kinds(kind, marker)
            CROSS JOIN LATERAL (
                SELECT count(*) AS writes
                FROM import_entity_written AS written
                WHERE written.import_id = owned.id AND written.kind = kinds.marker
            ) AS output
            "#,
            user.as_ref(),
            import_ids,
            WrittenKind::Document.as_ref(),
            WrittenKind::Database.as_ref(),
            WrittenKind::Row.as_ref(),
            WrittenKind::TasksFolder.as_ref(),
            WrittenKind::Task.as_ref(),
        )
        .fetch_one(&mut *tx)
        .await.map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        let count = |value| u32::try_from(value).map_err(anyhow::Error::from);
        Ok(ConfirmedNotionWrites {
            documents: count(counts.documents)?,
            databases: count(counts.databases)?,
            database_rows: count(counts.database_rows)?,
            partial_database_rows: count(counts.partial_database_rows)?,
            task_lists: count(counts.task_lists)?,
            tasks: count(counts.tasks)?,
            partial_tasks: count(counts.partial_tasks)?,
        })
    }
    #[tracing::instrument(skip_all, fields(import_id = %import_id, review_id = %review_id, facts = facts.len()), err)]
    async fn replace_database_outage(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        review_id: Uuid,
        expected: Option<&str>,
        facts: &[WrittenObject],
    ) -> Result<()> {
        self.replace_outage_snapshot(user, import_id, review_id, expected, facts)
            .await
    }

    #[tracing::instrument(skip_all, fields(import_id = %import_id), err)]
    async fn clear_database_reservation_failures(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        // Share the outage CAS lock, then obtain a fresh snapshot for deletion.
        sqlx::query_scalar!(
            r#"SELECT entity.id
               FROM import_entity AS entity
               WHERE entity.id = $2
                 AND (SELECT entity.user_id = $1 AND entity.source = 'notion'
                      AND entity.kind = 'data_source' OFFSET 0)
               FOR UPDATE OF entity"#,
            user.as_ref(),
            import_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .ok_or_else(|| anyhow::anyhow!("import item is missing or not owned by the caller"))?;
        let owned = sqlx::query_scalar!(
            r#"
WITH owned AS MATERIALIZED (
    SELECT entity.id FROM import_entity AS entity
    WHERE entity.id = $2 AND (SELECT entity.user_id OFFSET 0) = $1
      AND entity.source = 'notion' AND entity.kind = 'data_source'
), removed AS (
    DELETE FROM import_entity_written AS written USING owned
    WHERE written.import_id = owned.id AND written.kind = 'database_reservation_failure'
    RETURNING written.import_id
)
SELECT EXISTS (SELECT 1 FROM owned) AS "owned!"
        "#,
            user.as_ref(),
            import_id
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        if !owned {
            return Err(
                anyhow::anyhow!("import item is missing or not owned by the caller").into(),
            );
        }
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(review_id = %review, sources = import_ids.len(), included = included.len()), err)]
    async fn replace_dependency_inclusions(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        import_ids: &[Uuid],
        included: &[Uuid],
    ) -> Result<()> {
        let mut ids = import_ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let mut selected = included.to_vec();
        selected.sort_unstable();
        selected.dedup();
        if !selected.iter().all(|id| ids.binary_search(id).is_ok()) {
            return Err(import_core::ports::ImportError::NotReady(
                "The approved dependency selection does not match this review.",
            ));
        }
        if ids.is_empty() {
            return Ok(());
        }
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx_error)?;
        // The lateral fence keeps each ownership check behind its requested PK.
        // Lock in id order so concurrent approvals replace one another atomically.
        let locked = sqlx::query_scalar!(
            r#"SELECT owned.id AS "id!"
               FROM (SELECT id FROM UNNEST($3::uuid[]) AS wanted(id) ORDER BY id) AS wanted
               JOIN LATERAL (
                   SELECT entity.id FROM import_entity AS entity
                   WHERE entity.id = wanted.id AND (SELECT entity.user_id OFFSET 0) = $1
                     AND entity.review_id = $2 AND entity.source = 'notion'
                     AND entity.kind = 'data_source' AND entity.status = 'staged'
                   OFFSET 0 FOR UPDATE OF entity
               ) AS owned ON true"#,
            user.as_ref(),
            review,
            &ids,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        if locked.len() != ids.len() {
            return Err(import_core::ports::ImportError::NotReady(
                "This import review changed; reload it before approving.",
            ));
        }
        let scope = review.to_string();
        sqlx::query!(
            r#"DELETE FROM import_entity_written
               WHERE import_id = ANY($1::uuid[]) AND kind = 'dependency_included' AND object = $2"#,
            &locked,
            &scope,
        )
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        sqlx::query!(
            r#"INSERT INTO import_entity_written (import_id, kind, object, macro_id)
               SELECT selected.import_id, 'dependency_included', $1, $3
               FROM UNNEST($2::uuid[]) AS selected(import_id)
               ON CONFLICT (import_id, kind, object) DO NOTHING"#,
            &scope,
            &selected,
            review,
        )
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn record_task_notice(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        task_id: Uuid,
        reason: import_core::ports::TaskImportNoticeReason,
    ) -> Result<()> {
        let payload =
            serde_json::to_string(&import_core::ports::TaskImportNotice { task_id, reason })?;
        let owned = sqlx::query_scalar!(
            r#"
WITH owned AS MATERIALIZED (
    SELECT entity.id FROM import_entity AS entity
    WHERE entity.id = $2 AND (SELECT entity.user_id OFFSET 0) = $1
), inserted AS (
    INSERT INTO import_entity_written (import_id, kind, object, macro_id)
    SELECT owned.id, 'task_notice', $3, $4 FROM owned
    ON CONFLICT (import_id, kind, object) DO NOTHING
    RETURNING import_id
)
SELECT EXISTS (SELECT 1 FROM owned) AS "owned!"
        "#,
            user.as_ref(),
            import_id,
            payload,
            task_id
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        if !owned {
            return Err(
                anyhow::anyhow!("import item is missing or not owned by the caller").into(),
            );
        }
        Ok(())
    }

    #[tracing::instrument(skip(self, user, import_ids), fields(items=import_ids.len()), err)]
    async fn task_notice_counts(
        &self,
        user: &MacroUserIdStr<'static>,
        import_ids: &[Uuid],
    ) -> Result<Vec<import_core::ports::TaskImportNoticeCount>> {
        if import_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<_> = import_ids
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        let rows = sqlx::query!(
            r#"
SELECT written.import_id, written.object::jsonb ->> 'reason' AS reason,
    count(DISTINCT written.macro_id) AS "count!",
    bool_and((written.object::jsonb - ARRAY['task_id', 'reason']) = '{}'::jsonb
        AND (written.object::jsonb ->> 'task_id')::uuid = written.macro_id) AS valid
FROM UNNEST($2::uuid[]) AS wanted(import_id)
JOIN import_entity AS entity ON entity.id = wanted.import_id
    AND (SELECT entity.user_id OFFSET 0) = $1
JOIN import_entity_written AS written ON written.import_id = entity.id
    AND written.kind = 'task_notice'
GROUP BY written.import_id, written.object::jsonb ->> 'reason'
        "#,
            user.as_ref(),
            &ids
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.into_iter()
            .map(|row| {
                anyhow::ensure!(row.valid == Some(true), "invalid task notice identity");
                let reason = row
                    .reason
                    .ok_or_else(|| anyhow::anyhow!("task notice reason is missing"))?;
                Ok(import_core::ports::TaskImportNoticeCount {
                    import_id: row.import_id,
                    reason: serde_json::from_value(serde_json::Value::String(reason))?,
                    count: u32::try_from(row.count).map_err(anyhow::Error::from)?,
                })
            })
            .collect::<anyhow::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn clear_task_notices(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
    ) -> Result<()> {
        let owned = sqlx::query_scalar!(
            r#"
WITH owned AS MATERIALIZED (
    SELECT entity.id FROM import_entity AS entity
    WHERE entity.id = $2 AND (SELECT entity.user_id OFFSET 0) = $1
), removed AS (
    DELETE FROM import_entity_written AS written USING owned
    WHERE written.import_id = owned.id AND written.kind = 'task_notice'
    RETURNING written.import_id
)
SELECT EXISTS (SELECT 1 FROM owned) AS "owned!"
        "#,
            user.as_ref(),
            import_id
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        if !owned {
            return Err(
                anyhow::anyhow!("import item is missing or not owned by the caller").into(),
            );
        }
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(source_id = %source, database_id = %database), err)]
    async fn database_mapping(
        &self,
        user: &MacroUserIdStr<'static>,
        source: &import_notion_core::model::NotionId,
        database: Uuid,
        view: Option<&NotionId>,
    ) -> Result<Option<import_core::ports::RecordedDatabaseMapping>> {
        let table = sqlx::query!(
            r#"
            SELECT table_marker.macro_id, view_marker.macro_id AS "view_id?", COALESCE(holder.metadata->'warnings', '[]'::jsonb) AS "warnings!"
            FROM import_entity AS holder
            JOIN import_entity_written AS database_marker ON database_marker.import_id = holder.id
                AND database_marker.kind = 'database' AND database_marker.object = ''
            JOIN import_entity_written AS table_marker ON table_marker.import_id = holder.id
                AND table_marker.kind = 'table' AND table_marker.object = ''
            LEFT JOIN import_entity_written AS view_marker ON view_marker.import_id = holder.id
                AND view_marker.kind = 'view' AND view_marker.object = $4
            WHERE holder.source = 'notion' AND holder.kind = 'data_source'
                AND holder.foreign_id = $2 AND holder.status = 'imported'
                AND holder.entity_type = 'database' AND holder.entity_id = $3::uuid::text
                AND database_marker.macro_id = $3
                AND (holder.user_id = $1 OR holder.team_id = (SELECT team_id FROM team_user WHERE user_id = $1))
            "#,
            user.as_ref(), source.as_str(), database, view.map(NotionId::as_str),
        ).fetch_optional(&self.pool).await.map_err(map_sqlx_error)?;
        Ok(
            table.map(|row| import_core::ports::RecordedDatabaseMapping {
                table: databases_types::TableId::from_uuid(row.macro_id),
                view: row.view_id.map(databases_types::views::ViewId::from_uuid),
                warnings: import_core::models::FidelityWarning::decode_entries(&row.warnings),
            }),
        )
    }

    #[tracing::instrument(skip_all, fields(import_id = %import_id, warnings = warnings.len() as i64), err)]
    async fn record_warnings(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        warnings: &[import_core::models::FidelityWarning],
    ) -> Result<()> {
        if warnings.is_empty() {
            return Ok(());
        }
        let warnings = serde_json::json!(warnings);
        let changed = sqlx::query!(
            r#"
            UPDATE import_entity
            SET metadata = jsonb_set(metadata, '{warnings}', (
                SELECT COALESCE(jsonb_agg(DISTINCT loss), '[]'::jsonb)
                FROM jsonb_array_elements(COALESCE(metadata->'warnings', '[]'::jsonb) || $3::jsonb) AS loss
            )), updated_at = NOW()
            WHERE id = $2 AND user_id = $1 AND metadata->'plan' IS NOT NULL
            "#,
            user.as_ref(), import_id, warnings,
        ).execute(&self.pool).await.map_err(map_sqlx_error)?;
        if changed.rows_affected() != 1 {
            return Err(ImportError::Other(anyhow::anyhow!(
                "warning ledger row unavailable"
            )));
        }
        Ok(())
    }

    #[tracing::instrument(skip(self, import_ids, user), fields(rows = import_ids.len()), err)]
    async fn written(
        &self,
        user: &MacroUserIdStr<'static>,
        import_ids: &[Uuid],
    ) -> Result<Vec<WrittenObject>> {
        let rows = sqlx::query_as!(
            WrittenDbRow,
            r#"
            SELECT written.import_id, written.kind, written.object, written.macro_id
            FROM import_entity_written AS written
            JOIN import_entity AS entity ON entity.id = written.import_id
            WHERE entity.user_id = $1 AND written.import_id = ANY($2::uuid[])
            "#,
            user.as_ref(),
            import_ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.into_iter().map(WrittenObject::try_from).collect()
    }

    #[tracing::instrument(skip(self, objects, user), fields(objects = objects.len()), err)]
    async fn record_written(
        &self,
        user: &MacroUserIdStr<'static>,
        objects: &[WrittenObject],
    ) -> Result<Vec<WrittenObject>> {
        if objects.is_empty() {
            return Ok(Vec::new());
        }
        let import_ids: Vec<Uuid> = objects.iter().map(|object| object.import_id).collect();
        let kinds: Vec<String> = objects
            .iter()
            .map(|object| object.kind.as_ref().to_string())
            .collect();
        let names: Vec<String> = objects.iter().map(|object| object.object.clone()).collect();
        let macro_ids: Vec<Uuid> = objects.iter().map(|object| object.macro_id).collect();
        // The final SELECT sees the table as it was before the insert, so an
        // object comes back either as inserted now or as recorded earlier.
        let rows = sqlx::query_as!(
            WrittenDbRow,
            r#"
            WITH input AS (
                SELECT * FROM UNNEST($2::uuid[], $3::text[], $4::text[], $5::uuid[])
                    AS input(import_id, kind, object, macro_id)
            ),
            inserted AS (
                INSERT INTO import_entity_written (import_id, kind, object, macro_id)
                SELECT input.import_id, input.kind, input.object, input.macro_id
                FROM input
                JOIN import_entity AS entity ON entity.id = input.import_id
                    AND (SELECT entity.user_id OFFSET 0) = $1
                ON CONFLICT (import_id, kind, object) DO NOTHING
                RETURNING import_id, kind, object, macro_id
            )
            SELECT import_id AS "import_id!", kind AS "kind!", object AS "object!",
                   macro_id AS "macro_id!"
            FROM inserted
            UNION ALL
            SELECT written.import_id, written.kind, written.object, written.macro_id
            FROM input
            JOIN LATERAL (
                SELECT written.import_id, written.kind, written.object, written.macro_id
                FROM import_entity_written AS written
                WHERE written.import_id = input.import_id AND written.kind = input.kind
                  AND written.object = input.object
                OFFSET 0
            ) AS written ON true
            JOIN import_entity AS entity ON entity.id = written.import_id
                AND (SELECT entity.user_id OFFSET 0) = $1
            "#,
            user.as_ref(),
            &import_ids,
            &kinds,
            &names,
            &macro_ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        rows.into_iter().map(WrittenObject::try_from).collect()
    }
}

/// Lock `user`'s Google Drive run row while it is `importing` under
/// `attempt`; `false` when another attempt holds it (superseded).
async fn lock_attempt(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user: &MacroUserIdStr<'static>,
    attempt: RunAttempt,
) -> Result<bool> {
    let held = sqlx::query_scalar!(
        r#"
        SELECT 1 AS "one!" FROM import_run
        WHERE user_id = $1 AND source = 'google_drive' AND status = 'importing'
          AND attempt_id = $2
        FOR UPDATE
        "#,
        user.as_ref(),
        attempt.0,
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(map_sqlx_error)?;
    Ok(held.is_some())
}

impl PgImportRepo {
    /// [`NotionRunRepo::publish_drive_copy`] in the caller's transaction,
    /// which it leaves open holding the run, the ledger row and the
    /// document; `false` changes nothing.
    pub(crate) async fn publish_drive_copy_in(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        copy: &DriveCopy,
    ) -> Result<bool> {
        // Lock order everywhere: the run, then the ledger row, then the
        // document. Adoption takes runs `SKIP LOCKED`, so it never takes a
        // run under an in-flight publish, and a superseded attempt's publish
        // changes nothing.
        // "updatedAt" is left as created: it carries the Drive item's date.
        if !lock_attempt(tx, user, attempt).await? {
            return Ok(false);
        }
        let current = sqlx::query_scalar!(
            r#"
            SELECT entity.id
            FROM import_entity AS entity
            WHERE entity.id = $2 AND entity.user_id = $1 AND entity.source = 'google_drive'
              AND entity.status = 'importing'
              AND (
                  SELECT written.macro_id FROM import_entity_written AS written
                  WHERE written.import_id = entity.id AND written.kind = 'document'
                  ORDER BY CASE WHEN written.object = '' THEN 0
                                ELSE substring(written.object FROM 12)::int END DESC
                  LIMIT 1
              ) = $3
            FOR UPDATE OF entity
            "#,
            user.as_ref(),
            copy.row,
            copy.document,
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(map_sqlx_error)?;
        if current.is_none() {
            return Ok(false);
        }
        let document = copy.document.to_string();
        // A copy the upload finalizer already made Ready (an object stored
        // under the document's ordinary key) is published all the same: the
        // fence is on the run and the ledger row, not the document's state.
        let ready = (copy.publish
            && import_copies::publish_pending(tx, copy.document, user.as_ref(), copy.location)
                .await
                .map_err(anyhow::Error::from)?)
            || import_copies::hold_ready(tx, copy.document, user.as_ref())
                .await
                .map_err(anyhow::Error::from)?;
        if !ready {
            return Ok(false);
        }
        sqlx::query!(
            r#"
            UPDATE import_entity
            SET status = 'imported', entity_id = $3, entity_type = $4, waiting_on = NULL,
                last_error = NULL, updated_at = NOW()
            WHERE user_id = $1 AND id = $2 AND status = 'importing'
            "#,
            user.as_ref(),
            copy.row,
            document,
            copy.entity_type,
        )
        .execute(&mut **tx)
        .await
        .map_err(map_sqlx_error)?;
        // The linked copy is never a stale one: its fingerprint goes.
        sqlx::query!(
            r#"
            UPDATE import_entity_written SET fingerprint = NULL
            WHERE import_id = $1 AND kind = 'document' AND macro_id = $2
            "#,
            copy.row,
            copy.document,
        )
        .execute(&mut **tx)
        .await
        .map_err(map_sqlx_error)?;
        Ok(true)
    }
}

/// Resolve Drive copy `document` of row `row` as a stale copy, with the
/// ledger row locked. Only once the row is `imported` on a different copy
/// (a committed replacement), the copy is linked by no row, and it is one of
/// the row's earlier generations (not the latest) or a copy a renewal carried
/// over (`stale_copy`), with the fingerprint recorded when it was reserved.
/// Only a file, with the digest of its bytes in the fingerprint, can go,
/// and only to its owner's trash, while the documents crate proves it is as
/// the import made it (`import_copies::trash_copy`: under the document's row
/// lock, same name and folder, untrashed, one version of those bytes). A Doc,
/// a copy without a digest, or one not proven untouched is kept for good
/// (`stale_copy_kept`). A copy not created (yet) stays a candidate until its
/// reservation is an hour old. Any other case waits.
async fn resolve_stale_copy_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user: &MacroUserIdStr<'static>,
    row: Uuid,
    document: Uuid,
) -> Result<StaleCopyOutcome> {
    let candidate = sqlx::query!(
        r#"
        SELECT written.kind, written.object, written.fingerprint AS "fingerprint!"
        FROM import_entity AS entity
        JOIN import_entity_written AS written ON written.import_id = entity.id
        WHERE entity.id = $2 AND entity.user_id = $1 AND entity.source = 'google_drive'
          AND entity.status = 'imported' AND entity.entity_id IS NOT NULL
          AND entity.entity_id <> $3
          AND written.macro_id = $4 AND written.fingerprint IS NOT NULL
          AND NOT EXISTS (
              SELECT 1 FROM import_entity AS other WHERE other.user_id = $1 AND other.entity_id = $3
          )
          AND (
              written.kind = 'stale_copy'
              OR (written.kind = 'document' AND (
                  SELECT latest.macro_id FROM import_entity_written AS latest
                  WHERE latest.import_id = entity.id AND latest.kind = 'document'
                  ORDER BY CASE WHEN latest.object = '' THEN 0
                                ELSE substring(latest.object FROM 12)::int END DESC
                  LIMIT 1
              ) IS DISTINCT FROM $4)
          )
        FOR UPDATE OF entity, written
        "#,
        user.as_ref(),
        row,
        document.to_string(),
        document,
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(map_sqlx_error)?;
    let Some(candidate) = candidate else {
        // Not a candidate (now). When no document has the id, content stored
        // under it is nobody's (no generation reuses an id).
        return Ok(
            if import_copies::exists(tx, document)
                .await
                .map_err(anyhow::Error::from)?
            {
                StaleCopyOutcome::Waiting
            } else {
                StaleCopyOutcome::Absent
            },
        );
    };
    let fingerprint: CopyFingerprint = serde_json::from_value(candidate.fingerprint)?;
    let removal = match &fingerprint.content {
        Some(content) => import_copies::trash_copy(
            tx,
            document,
            user.as_ref(),
            &fingerprint.name,
            fingerprint.folder,
            content,
        )
        .await
        .map_err(anyhow::Error::from)?,
        // A Doc, or a copy reserved before files recorded their bytes:
        // nothing proves it untouched, so it is kept once it exists.
        None => {
            if import_copies::exists(tx, document)
                .await
                .map_err(anyhow::Error::from)?
            {
                import_copies::CopyRemoval::Touched
            } else {
                import_copies::CopyRemoval::Missing
            }
        }
    };
    Ok(match removal {
        import_copies::CopyRemoval::Trashed => {
            settle_stale_marker(tx, row, &candidate.kind, &candidate.object, document, false)
                .await?;
            StaleCopyOutcome::Trashed
        }
        import_copies::CopyRemoval::Touched => {
            settle_stale_marker(tx, row, &candidate.kind, &candidate.object, document, true)
                .await?;
            StaleCopyOutcome::Kept
        }
        // Not created (yet): a writer that reserved it may still, so it
        // stays a candidate until the reservation is an hour old (no writer
        // outlives its lease that long); content under the id is nobody's.
        import_copies::CopyRemoval::Missing => {
            sqlx::query!(
                r#"
                UPDATE import_entity_written SET fingerprint = NULL
                WHERE import_id = $1 AND kind = $2 AND object = $3
                  AND created_at < NOW() - interval '1 hour'
                "#,
                row,
                candidate.kind,
                candidate.object,
            )
            .execute(&mut **tx)
            .await
            .map_err(map_sqlx_error)?;
            StaleCopyOutcome::Absent
        }
    })
}

/// Pages of recent stale-copy candidates read per discovery, past which
/// those that must wait are decided once their reservation's hour is up.
const STALE_PAGES: usize = 10;

/// A stale-copy candidate as discovery reads it.
struct StaleCandidate {
    user_id: String,
    import_id: Uuid,
    kind: String,
    object: String,
    macro_id: Uuid,
    created_at: chrono::DateTime<chrono::Utc>,
}

/// Where a page of candidates ends: the next page starts after it.
struct StaleCursor {
    created_at: chrono::DateTime<chrono::Utc>,
    import_id: Uuid,
    kind: String,
    object: String,
}

impl StaleCandidate {
    fn cursor(&self) -> StaleCursor {
        StaleCursor {
            created_at: self.created_at,
            import_id: self.import_id,
            kind: self.kind.clone(),
            object: self.object.clone(),
        }
    }

    fn copy(&self) -> Result<StaleCopy> {
        Ok(StaleCopy {
            user: MacroUserIdStr::parse_from_str(&self.user_id)
                .map_err(|error| anyhow::anyhow!("unparseable import user: {error:?}"))?
                .into_owned(),
            row: self.import_id,
            document: self.macro_id,
        })
    }
}

/// Unresolved stale-copy candidates (earlier generations of rows settled
/// on another copy, and copies a renewal carried over, fingerprint kept,
/// linked by no other row) reserved over an hour ago (`expired`) or not,
/// after `after`, oldest first. Without a user: only owners flagged for a
/// sweep (`stale_sweep`) with no Drive write running, for the reaper.
async fn stale_candidates(
    pool: &sqlx::PgPool,
    user: Option<&str>,
    expired: bool,
    after: Option<&StaleCursor>,
    limit: usize,
) -> Result<Vec<StaleCandidate>> {
    Ok(sqlx::query_as!(
        StaleCandidate,
        r#"
        SELECT entity.user_id, written.import_id, written.kind, written.object,
               written.macro_id, written.created_at
        FROM import_entity AS entity
        JOIN import_entity_written AS written ON written.import_id = entity.id
        WHERE entity.source = 'google_drive'
          AND entity.user_id IN (
              SELECT run.user_id FROM import_run AS run
              WHERE run.source = 'google_drive'
                AND (($1::text IS NOT NULL AND run.user_id = $1)
                     OR ($1::text IS NULL AND run.stale_sweep
                         AND run.status NOT IN ('running', 'importing')))
          )
          AND entity.status = 'imported'
          AND entity.entity_id IS DISTINCT FROM written.macro_id::text
          AND written.fingerprint IS NOT NULL
          AND written.kind IN ('document', 'stale_copy')
          AND (written.created_at < NOW() - interval '1 hour') = $3
          AND NOT EXISTS (
              SELECT 1 FROM import_entity AS other
              WHERE other.user_id = entity.user_id AND other.entity_id = written.macro_id::text
          )
          AND ($4::timestamptz IS NULL
               OR (written.created_at, written.import_id, written.kind, written.object)
                  > ($4, $5, $6, $7))
        ORDER BY written.created_at, written.import_id, written.kind, written.object
        LIMIT $2
        "#,
        user,
        i64::try_from(limit).unwrap_or(i64::MAX),
        expired,
        after.map(|after| after.created_at),
        after.map(|after| after.import_id),
        after.map(|after| after.kind.as_str()),
        after.map(|after| after.object.as_str()),
    )
    .fetch_all(pool)
    .await
    .map_err(map_sqlx_error)?)
}

/// Mark a stale copy resolved: trashed, or `kept` as the owner's. A
/// generation marker stays (its generation stays taken) with its
/// fingerprint cleared, plus a `stale_copy_kept` marker when kept; a
/// carried-over `stale_copy` marker goes, or becomes `stale_copy_kept`.
async fn settle_stale_marker(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: Uuid,
    kind: &str,
    object: &str,
    document: Uuid,
    kept: bool,
) -> Result<()> {
    if kind == "stale_copy" {
        if kept {
            sqlx::query!(
                r#"
                UPDATE import_entity_written SET kind = 'stale_copy_kept', fingerprint = NULL
                WHERE import_id = $1 AND kind = 'stale_copy' AND object = $2
                "#,
                row,
                object,
            )
            .execute(&mut **tx)
            .await
            .map_err(map_sqlx_error)?;
        } else {
            sqlx::query!(
                "DELETE FROM import_entity_written WHERE import_id = $1 AND kind = 'stale_copy' AND object = $2",
                row,
                object,
            )
            .execute(&mut **tx)
            .await.map_err(map_sqlx_error)?;
        }
        return Ok(());
    }
    sqlx::query!(
        r#"
        UPDATE import_entity_written SET fingerprint = NULL
        WHERE import_id = $1 AND kind = 'document' AND object = $2
        "#,
        row,
        object,
    )
    .execute(&mut **tx)
    .await
    .map_err(map_sqlx_error)?;
    if kept {
        sqlx::query!(
            r#"
            INSERT INTO import_entity_written (import_id, kind, object, macro_id)
            VALUES ($1, 'stale_copy_kept', $2, $3)
            ON CONFLICT DO NOTHING
            "#,
            row,
            document.to_string(),
            document,
        )
        .execute(&mut **tx)
        .await
        .map_err(map_sqlx_error)?;
    }
    Ok(())
}

/// How many times a cancel that keeps losing deadlocks is tried.
const CANCEL_ATTEMPTS: u8 = 3;

/// Why one attempt at a cancel failed.
enum CancelFailure {
    /// It lost a deadlock (40P01) and changed nothing: try again.
    Deadlock,
    /// Anything else, a lock or statement timeout being
    /// [`ImportError::LedgerBusy`].
    Failed(ImportError),
}

impl From<sqlx::Error> for CancelFailure {
    fn from(error: sqlx::Error) -> Self {
        let deadlock = error
            .as_database_error()
            .and_then(|error| error.code())
            .is_some_and(|code| code == "40P01");
        if deadlock {
            Self::Deadlock
        } else {
            Self::Failed(bounded(error))
        }
    }
}

/// The outbox's write failing inside the cancel's transaction: its
/// database error is classified like the cancel's own statements.
fn produce_failure(error: AgentSessionError) -> CancelFailure {
    let code = match &error {
        AgentSessionError::Fold(report) => report
            .downcast_current_context::<sqlx::Error>()
            .and_then(|error| error.as_database_error())
            .and_then(|error| error.code())
            .map(|code| code.into_owned()),
        _ => None,
    };
    match code.as_deref() {
        Some("40P01") => CancelFailure::Deadlock,
        Some("55P03" | "57014") => CancelFailure::Failed(ImportError::LedgerBusy),
        _ => CancelFailure::Failed(ImportError::Db(rootcause::report!(error).into_dynamic())),
    }
}

impl PgImportRepo {
    /// One attempt at [`NotionRunRepo::cancel_reviewed_run`], in one bounded
    /// transaction.
    async fn try_cancel_reviewed_run<Event>(
        &self,
        user: &MacroUserIdStr<'static>,
        event: &Event,
    ) -> std::result::Result<Option<CancelledRun>, CancelFailure>
    where
        Event: Fn(&ReviewedRun) -> Option<PendingNotification> + Send + Sync,
    {
        let source = self.workspace_source.as_ref();
        let mut transaction = begin_held(&self.pool, true).await?;
        let Some(row) = sqlx::query!(
            r#"
            UPDATE import_run AS run
            SET status = 'dismissed', error = 'Cancelled', error_kind = NULL, updated_at = NOW(),
                lease_owner = NULL, lease_expires_at = NULL
            FROM (
                SELECT user_id, source, status FROM import_run
                WHERE user_id = $1 AND source = $2 AND status IN ('running', 'importing')
                FOR UPDATE
            ) AS before
            WHERE run.user_id = before.user_id AND run.source = before.source
            RETURNING before.status::text AS "was!", run.error, run.review_id,
                      run.review_session_id
            "#,
            user.as_ref(),
            source,
        )
        .fetch_optional(&mut *transaction)
        .await?
        else {
            return Ok(None);
        };
        let mut released = Vec::new();
        let writing = row.was == "importing";
        if let Some(review) = row.review_id.filter(|_| writing) {
            // The run, then the rows waiting on the review's rows, then those
            // rows: waiters before the rows they wait on, the order a claim,
            // a wait registration and a held failure or finish take.
            sqlx::query_scalar!(
                r#"
                SELECT waiter.id FROM import_entity AS waiter
                WHERE waiter.status = 'importing' AND waiter.waiting_on IN (
                    SELECT id FROM import_entity
                    WHERE user_id = $1 AND source = $2 AND review_id = $3 AND status = 'importing'
                )
                ORDER BY waiter.id
                FOR UPDATE OF waiter
                "#,
                user.as_ref(),
                source,
                review,
            )
            .fetch_all(&mut *transaction)
            .await?;
            let own = sqlx::query_scalar!(
                r#"
                SELECT id FROM import_entity
                WHERE user_id = $1 AND source = $2 AND review_id = $3 AND status = 'importing'
                ORDER BY id
                FOR UPDATE
                "#,
                user.as_ref(),
                source,
                review,
            )
            .fetch_all(&mut *transaction)
            .await?;
            // Parked rows too: nothing is left writing them.
            sqlx::query!(
                r#"
                UPDATE import_entity
                SET status = 'staged', last_error = 'Cancelled', team_id = NULL,
                    waiting_on = NULL, updated_at = NOW()
                WHERE id = ANY($1::uuid[]) AND status = 'importing'
                "#,
                &own,
            )
            .execute(&mut *transaction)
            .await?;
            released = super::release_waiters(
                &mut transaction,
                &own,
                import_core::models::TEAMMATE_STOPPED,
            )
            .await?;
        }
        let run = ReviewedRun {
            status: RunStatus::Dismissed,
            error: row.error,
            review: row
                .review_id
                .zip(row.review_session_id)
                .map(|(review_id, session_id)| RunReview {
                    review_id,
                    session_id: AgentSessionId::new_from_uuid(session_id),
                }),
        };
        // Only a write settles its review; a cancelled plan was never approved.
        let pending = if writing { event(&run) } else { None };
        let span = tracing::Span::current();
        span.record("released", released.len());
        span.record("notified", pending.is_some());
        if let (Some(pending), Some(notifications)) = (pending, &self.notifications) {
            notifications
                .produce(&mut *transaction, &pending)
                .await
                .map_err(produce_failure)?;
        }
        transaction.commit().await?;
        Ok(Some(CancelledRun { run, released }))
    }
}
