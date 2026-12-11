//! Telling the agent session that presented a plan's review what became of
//! it: `import.planned` once the plan is ready to approve, and
//! `review.settled` with the final report once its write ends, however it
//! ended.
//!
//! Each event is produced in the transaction that moves the run (see
//! [`NotionRunRepo::transition_reviewed_run`]), so the session hears of every
//! change exactly when it happens, from whichever process made it.

use crate::service::ImportMcpTools;
use agent_runtime_protocol_core::notification::{
    ImportItem, ImportOutcome, ImportPlan, ImportSettlement, ImportWorkspace, MAX_IMPORT_ITEMS,
    NotificationEvent, ReviewSettlement,
};
use agent_session_core::notifications::{PendingNotification, ProduceNotification};
use import_notion_core::ports::NotionConnections;
use integrations_core::service::McpConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::super::ImportServiceImpl;
use super::super::hubspot_workspace::withdraw_kept_companies;
use super::super::notion_workspace::{
    add_plan_warnings, confirmed_import_ids, notice_import_ids, report,
};
use crate::models::{
    CancelledRun, ImportSource, ImportStatus, NotionImportReport, NotionReportItem, ReviewedRun,
    RunErrorKind, RunStatus, WrittenKind, explain_failure,
};
use crate::ports::{
    CanonicalImportRepo, EntityCreator, ImportRepo, NotionPlanRepo, NotionRunRepo, Result,
    RunLease, SlackWorkspaceSource, WorkspaceWriter, WrittenObjects,
};

/// Longest title, error or reason a settlement carries, in characters.
const MAX_TEXT_CHARS: usize = 300;

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    test_visible! {
    /// End the user's write: move the run from `importing` to `to` (a
    /// cancelled run stays `dismissed`) and tell the session presenting its
    /// review how it went. With the writer's `held` lease, the run moves
    /// only while that lease, and an `importing` run only while its attempt,
    /// still holds it. Returns whether the run moved.
    pub(in crate::service) async fn end_write(
        &self,
        user: &MacroUserIdStr<'static>,
        to: RunStatus,
        error: Option<&str>,
        error_kind: Option<RunErrorKind>,
        held: Option<RunLease>,
    ) -> Result<bool> {
        self.settle_write(
            user,
            &[RunStatus::Importing, RunStatus::Dismissed],
            to,
            error,
            error_kind,
            held,
        )
        .await
    }
    }

    /// Cancel the user's plan or write. A write settles here, in the
    /// cancel's own transaction: its rows go back to staged and the session
    /// presenting its review hears that it was cancelled, so the settlement
    /// never waits for a job that may be gone. Returns the cancelled run.
    pub(in crate::service) async fn cancel_write(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<CancelledRun>> {
        // Read before the run moves, as a write's end reads it.
        let report = self.report_with_write_counts(user, true).await?;
        let root_folder = self.repo.root_folder(user).await?;
        let source = self.workspace_source;
        self.repo
            .cancel_reviewed_run(user, |run| {
                let review = run.review?;
                let settlement = settlement(source, &report, root_folder, run, None)?;
                produce(ProduceNotification {
                    session_id: review.session_id,
                    event: NotificationEvent::ReviewSettled {
                        review: review.review_id,
                        settlement: ReviewSettlement::Import { import: settlement },
                    },
                    dedupe_key: None,
                    wake: true,
                })
            })
            .await
    }

    async fn settle_write(
        &self,
        user: &MacroUserIdStr<'static>,
        from: &[RunStatus],
        to: RunStatus,
        error: Option<&str>,
        error_kind: Option<RunErrorKind>,
        held: Option<RunLease>,
    ) -> Result<bool> {
        // Read before the run moves: once it has, the rows still claimed go
        // back to staged and no longer say they were part of this write.
        let report = self.report_with_write_counts(user, true).await?;
        let root_folder = self.repo.root_folder(user).await?;
        let source = self.workspace_source;
        let moved = self
            .repo
            .transition_reviewed_run(user, from, to, error, error_kind, held, |run| {
                let review = run.review?;
                let settlement = settlement(source, &report, root_folder, run, error_kind)?;
                produce(ProduceNotification {
                    session_id: review.session_id,
                    event: NotificationEvent::ReviewSettled {
                        review: review.review_id,
                        settlement: ReviewSettlement::Import { import: settlement },
                    },
                    dedupe_key: None,
                    wake: true,
                })
            })
            .await?;
        Ok(moved.is_some())
    }

    test_visible! {
    /// Finish planning: move the run from `running` to `to` and, once the
    /// plan is ready, tell the session presenting its review. With the
    /// planner's `held` lease, only while that lease and its attempt still
    /// hold the run (a planning lease names no review). Returns whether the
    /// run moved.
    pub(in crate::service) async fn end_plan(
        &self,
        user: &MacroUserIdStr<'static>,
        to: RunStatus,
        error: Option<&str>,
        error_kind: Option<RunErrorKind>,
        held: Option<RunLease>,
    ) -> Result<bool> {
        let report = self.current_report(user).await?;
        let source = self.workspace_source;
        let moved = self
            .repo
            .transition_reviewed_run(
                user,
                &[RunStatus::Running],
                to,
                error,
                error_kind,
                held,
                |run| {
                    let review = run.review?;
                    if run.status != RunStatus::Ready {
                        return None;
                    }
                    produce(ProduceNotification {
                        session_id: review.session_id,
                        event: NotificationEvent::ImportPlanned {
                            review: review.review_id,
                            plan: plan(source, &report)?,
                        },
                        dedupe_key: None,
                        wake: true,
                    })
                },
            )
            .await?;
        Ok(moved.is_some())
    }
    }

    test_visible! {
    /// The report on the user's current plan as the ledger has it now,
    /// without adopting or settling anything.
    pub(in crate::service) async fn current_report(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<NotionImportReport> {
        self.report_with_write_counts(user, false).await
    }
    }

    async fn report_with_write_counts(
        &self,
        user: &MacroUserIdStr<'static>,
        settling_write: bool,
    ) -> Result<NotionImportReport> {
        let run = self
            .repo
            .list_runs(user)
            .await?
            .into_iter()
            .find(|run| run.source == self.workspace_source);
        let rows = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?;
        let ids = notice_import_ids(run.as_ref(), &rows);
        let notices = self.repo.task_notice_counts(user, &ids).await?;
        let mut report = report(run.as_ref(), &rows, &notices)?;
        add_plan_warnings(
            &mut report,
            run.as_ref()
                .map(|run| run.plan_warnings.clone())
                .unwrap_or_default(),
        );
        if self.workspace_source == ImportSource::Notion
            && let Some(writes) = self
                .confirmed_report_writes(run.as_ref(), user, &rows, settling_write)
                .await?
        {
            report.imported = writes
                .documents
                .saturating_add(writes.databases)
                .saturating_add(writes.task_lists);
            report.documents = writes.documents;
            report.databases = writes.databases;
            report.database_rows = writes.database_rows;
            report.task_rows = writes.tasks;
            report.confirmed = Some(writes);
        }
        report.on_team = self.repo.user_team_id(user).await?.is_some();
        if let Some(crm) = report.hubspot.as_mut().or(report.attio.as_mut()) {
            // A record this import created carries its CRM marker; one it
            // matched by natural key or linked from a teammate does not.
            let imported: Vec<Uuid> = rows
                .iter()
                .filter(|row| {
                    row.user_id == user.as_ref()
                        && row.review_id.is_some()
                        && row.review_id == report.review_id
                        && row.status == ImportStatus::Imported
                })
                .map(|row| row.id)
                .collect();
            let created: std::collections::HashSet<Uuid> = self
                .repo
                .written(user, &imported)
                .await?
                .into_iter()
                .filter(|object| object.kind == WrittenKind::CrmRecord)
                .map(|object| object.import_id)
                .collect();
            crm.created = u32::try_from(created.len()).unwrap_or(u32::MAX);
            crm.linked =
                u32::try_from(imported.len().saturating_sub(created.len())).unwrap_or(u32::MAX);
            withdraw_kept_companies(
                crm,
                report.review_id,
                rows.iter().filter(|row| row.user_id == user.as_ref()),
                &created,
            );
        }
        Ok(report)
    }

    async fn confirmed_report_writes(
        &self,
        run: Option<&crate::models::ImportRun>,
        user: &MacroUserIdStr<'static>,
        rows: &[crate::models::ImportEntity],
        settling_write: bool,
    ) -> Result<Option<crate::models::ConfirmedNotionWrites>> {
        let finished = settling_write || run.is_some_and(|run| run.status == RunStatus::Completed);
        let stopped = run.is_some_and(|run| {
            run.review_id.is_some()
                && matches!(run.status, RunStatus::Failed | RunStatus::Dismissed)
        });
        if !(finished || stopped) {
            return Ok(None);
        }
        let ids = confirmed_import_ids(run, rows);
        let writes = self.repo.confirmed_notion_writes(user, &ids).await?;
        // A failed or dismissed planning run can have a review but no write receipts.
        Ok((finished || writes != Default::default()).then_some(writes))
    }
}

/// Validate an event and capture the producing span; a malformed event is
/// dropped rather than holding the run in its old state.
fn produce(input: ProduceNotification) -> Option<PendingNotification> {
    PendingNotification::new(input)
        .inspect_err(|error| tracing::warn!(error = ?error, "could not produce an import event"))
        .ok()
}

/// The workspace a `source` import reads; `None` for Slack, which has no
/// reviewed workspace run.
fn workspace(source: ImportSource) -> Option<ImportWorkspace> {
    match source {
        ImportSource::Notion => Some(ImportWorkspace::Notion),
        ImportSource::Linear => Some(ImportWorkspace::Linear),
        ImportSource::Jira => Some(ImportWorkspace::Jira),
        ImportSource::Asana => Some(ImportWorkspace::Asana),
        ImportSource::Hubspot => Some(ImportWorkspace::Hubspot),
        ImportSource::Attio => Some(ImportWorkspace::Attio),
        ImportSource::Clickup => Some(ImportWorkspace::Clickup),
        ImportSource::GoogleDrive => Some(ImportWorkspace::GoogleDrive),
        ImportSource::Slack => None,
    }
}

/// What the plan in `report` proposes.
fn plan(source: ImportSource, report: &NotionImportReport) -> Option<ImportPlan> {
    Some(ImportPlan {
        source: workspace(source)?,
        copy: report.copy,
        task_lists: report.tasks,
        skipped: report.skip,
        by_hand: report.hand,
    })
}

/// The final report of the write `report` describes, now that `run` ended
/// it; `None` while the run has not ended.
fn settlement(
    source: ImportSource,
    report: &NotionImportReport,
    root_folder: Option<Uuid>,
    run: &ReviewedRun,
    error_kind: Option<RunErrorKind>,
) -> Option<ImportSettlement> {
    let outcome = match run.status {
        RunStatus::Completed => ImportOutcome::Completed,
        RunStatus::Failed => ImportOutcome::Failed,
        RunStatus::Dismissed => ImportOutcome::Cancelled,
        RunStatus::Running | RunStatus::Ready | RunStatus::Importing => return None,
    };
    let failures = items(&report.failures);
    let hand_items = items(&report.hand_items);
    let details_truncated = report.settlement_lists_truncated
        || (report.failure_count as usize) > failures.len()
        || report.hand_items.len() > hand_items.len();
    Some(ImportSettlement {
        warnings: report.warnings.clone(),
        source: workspace(source)?,
        outcome,
        // A failed write says why from its kind; a cancelled or partial one
        // keeps Macro's own sentence. Never the importer's raw error.
        error: match run.status {
            RunStatus::Failed => Some(bounded(&explain_failure(error_kind, source))),
            _ => run.error.as_deref().map(bounded),
        },
        error_kind: (run.status == RunStatus::Failed)
            .then_some(error_kind)
            .flatten(),
        imported: report.imported,
        planned: report.copy + report.tasks,
        documents: report.documents,
        databases: report.databases,
        database_rows: report.database_rows,
        partial_database_rows: report
            .confirmed
            .as_ref()
            .map_or(0, |writes| writes.partial_database_rows),
        task_lists: report
            .confirmed
            .as_ref()
            .map_or(report.tasks, |writes| writes.task_lists),
        task_rows: report.task_rows,
        skipped: report.skip,
        not_written: report.waiting + report.writing,
        shared_with_team: report.shared_with_team,
        already_in_macro: report.already_in_macro,
        waiting_on_teammates: report.waiting_on_teammates,
        root_folder_id: root_folder,
        failures,
        failure_count: Some(report.failure_count),
        details_truncated,
        hand_items,
    })
}

fn items(items: &[NotionReportItem]) -> Vec<ImportItem> {
    items
        .iter()
        .take(MAX_IMPORT_ITEMS)
        .map(|item| ImportItem {
            title: bounded(&item.title),
            url: item.url.clone(),
            reason: item.reason.as_deref().map(bounded),
        })
        .collect()
}

fn bounded(text: &str) -> String {
    let mut chars = text.chars();
    let mut bounded: String = chars.by_ref().take(MAX_TEXT_CHARS).collect();
    if chars.next().is_some() {
        bounded.push('…');
    }
    bounded
}
