//! Issue tracker planning and writes. The shared workspace engine owns jobs,
//! leases, approval, cancellation, adoption and session notifications.

use crate::service::ImportMcpTools;
use connectors_core::service::McpConnectionsService;
use futures::StreamExt;
use import_notion_core::ports::NotionConnections;
use import_tracker_core::model::{Group, Inventory, Issue, TrackerError};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tracing::Instrument;
use uuid::Uuid;

use super::notion_workspace::{sharing, triage};
use super::workspace::run::{JobControl, WriteSet};
use super::{ImportServiceImpl, NOTION_IMPORT_MODEL};
use crate::models::{
    ImportEntity, ImportKind, ImportSource, ImportStatus, NotionDecision, NotionImportReport,
    NotionJob, NotionPlanItem, NotionSharing, NotionWriteChoices, RunStatus, ScanCounts, TeamClaim,
    WrittenKind, WrittenObject,
};
use crate::ports::{
    CanonicalImportRepo, EntityCreator, ImportError, ImportRepo, ImportVisibility,
    ImportedTaskProperties, NotionPlanRepo, NotionRunRepo, PlanRow, Result, ReviewedApproval,
    SharedEntity, SlackWorkspaceSource, SourceDates, TrackerTaskRelations, WorkspaceWriter,
    WrittenObjects,
};

pub(in crate::service) mod claim;
#[cfg(not(any(test, feature = "test-utils")))]
pub(in crate::service) mod plan;
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod plan;
#[cfg(not(any(test, feature = "test-utils")))]
pub(in crate::service) mod values;
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod values;

#[cfg(test)]
mod test;

/// Source payload kept alongside the shared plan metadata. Writing never
/// rescans a tracker after approval, so the review remains an exact snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
enum TrackerObject {
    Group(Group),
    Issue(Box<Issue>),
}

/// The plan of any reviewed source's row; approval reads nothing else, so
/// tracker and HubSpot plans share it.
#[derive(Debug, Clone, Deserialize)]
struct Planned {
    plan: NotionPlanItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrackerMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
    title: String,
    url: Option<String>,
    summary: Option<String>,
    plan: NotionPlanItem,
    object: TrackerObject,
}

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
    #[tracing::instrument(skip_all, fields(source = self.workspace_source.as_ref()), err)]
    pub(super) async fn plan_tracker(
        &self,
        user: &MacroUserIdStr<'static>,
        sharing: NotionSharing,
        control: &JobControl,
    ) -> Result<()> {
        // Checked again here, so a run adopted after its flag went off reads
        // nothing.
        self.check_rolled_out(user).await?;
        let connection = self
            .trackers
            .get(&self.workspace_source)
            .ok_or(TrackerError::NotConnected)?;
        let (counts, scanned) = tokio::sync::watch::channel(ScanCounts::default());
        let walk = async {
            let found = connection
                .inventory(user, &|issues, groups| {
                    counts.send_replace(ScanCounts {
                        pages: u32::try_from(issues).unwrap_or(u32::MAX),
                        data_sources: u32::try_from(groups).unwrap_or(u32::MAX),
                    });
                })
                .await;
            drop(counts);
            found
        };
        let (found, ()) = tokio::join!(
            walk,
            super::workspace::scan::record_scan(
                &self.repo,
                user,
                scanned,
                self.workspace_source,
                None
            )
        );
        let found = found?;
        if control.reason().is_some() {
            return Ok(());
        }
        // Kept on the run, not on a row: a plan can have no rows, or a first
        // row an earlier import already holds.
        self.repo
            .set_plan_warnings(user, self.workspace_source, &found.warnings)
            .await?;
        let on_team = self.repo.user_team_id(user).await?.is_some();
        let mut rows = plan::rows(self.workspace_source, &found, sharing, on_team)?;
        let copies = super::lifecycle::team_copies(
            &self.repo,
            self.creator.as_ref(),
            user,
            &rows
                .iter()
                .map(|row| row.foreign_id.clone())
                .collect::<Vec<_>>(),
        )
        .await?;
        plan::link_existing(&mut rows, &copies)?;
        super::lifecycle::replace_plan(
            &self.repo,
            self.creator.as_ref(),
            user,
            self.workspace_source,
            &rows,
        )
        .await?;
        self.notify(user).await;
        let items = plan::triage_items(&rows, &found)?;
        let batches = triage::decide(
            &items,
            self.workspace_source,
            sharing,
            || {
                let service = self.clone();
                let user = user.clone();
                async move { service.admit_ai(&user).await.map_err(anyhow::Error::from) }
            },
            self.recorder.as_ref(),
            ai_usage_core::UsageContext::new(ai_usage_core::AiFeature::Import, user.clone()),
            NOTION_IMPORT_MODEL,
        );
        let mut batches = std::pin::pin!(batches);
        let mut verdicts = HashMap::new();
        while let Some(batch) = batches.next().await {
            if control.reason().is_some() {
                return Ok(());
            }
            verdicts.extend(batch);
            let decided = plan::decide(&rows, &verdicts, sharing, on_team)?;
            self.repo
                .update_plan_rows(user, self.workspace_source, &decided)
                .await?;
            self.notify(user).await;
        }
        // Empty groups and issues outside a visible group need no model call.
        let decided = plan::decide(&rows, &verdicts, sharing, on_team)?;
        self.repo
            .update_plan_rows(user, self.workspace_source, &decided)
            .await?;
        Ok(())
    }
    }

    /// Refuse a source whose import is not rolled out to the user, before
    /// anything of it is read. Checked before a run starts and again before
    /// planning reads the source (tracker and CRM imports alike), so a run
    /// adopted after its flag went off reads nothing.
    ///
    /// A source whose API Macro cannot read for this user at all (the
    /// connector catalog lists its app for MCP only, or not at all) is
    /// [`ImportError::SourceUnavailable`]: connecting it would not help.
    pub(super) async fn check_rolled_out(&self, user: &MacroUserIdStr<'static>) -> Result<()> {
        let source = self.workspace_source;
        if !self.rollout.enabled_for(user, source).await {
            return Err(ImportError::NotRolledOut(source));
        }
        if !self
            .api_access
            .reachable(user, source)
            .await
            .map_err(ImportError::Other)?
        {
            return Err(ImportError::SourceUnavailable(source));
        }
        Ok(())
    }

    pub(super) async fn start_tracker_write(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        choices: NotionWriteChoices,
    ) -> Result<NotionImportReport> {
        // The rollout flag is a write kill switch too: an approval after it
        // went off changes nothing.
        self.check_rolled_out(user).await?;
        let rows = self
            .repo
            .list(
                user,
                Some(self.workspace_source),
                Some(ImportStatus::Staged),
            )
            .await
            .map_err(ImportError::not_started)?;
        let planned: Vec<_> = rows
            .into_iter()
            .filter(|row| row.review_id == Some(review) && row.user_id == user.as_ref())
            .collect();
        if planned.is_empty() {
            return Err(crate::ports::UnreviewableRun::NothingLeft.into());
        }
        let mut approval = ReviewedApproval::default();
        for row in &planned {
            let meta: Planned = serde_json::from_value(row.metadata.clone())
                .map_err(|error| ImportError::from(error).not_started())?;
            if meta.plan.shareable {
                if choices.personal.contains(&row.id) {
                    approval.personal.push(row.id);
                } else if choices.shared.contains(&row.id) {
                    approval.shared.push(row.id);
                }
            }
            if choices.excluded.contains(&row.id)
                || meta.plan.decision == Some(NotionDecision::Skip)
            {
                approval.discard.push(row.id);
            } else if meta.plan.decision == Some(NotionDecision::Copy) {
                approval.claim.push(row.id);
            }
        }
        // One transaction: the fence (a stale card never approves the
        // replacement plan), the sharing choices, the exclusions and the rows
        // to write. A process that stops before it commits changed nothing;
        // one that stops after leaves exactly the claimed rows, which an
        // adopted write resumes; a refused write changes nothing.
        self.repo
            .approve_reviewed_write(user, self.workspace_source, review, &approval)
            .await
            .map_err(ImportError::not_started)?;
        let lease = self
            .hold_new_run(
                user,
                RunStatus::Importing,
                &NotionJob::Write { review_id: review },
            )
            .await?;
        let service = self.clone();
        let owner = user.clone();
        self.jobs.tracker.spawn(
            async move {
                service
                    .write_plan(
                        &owner,
                        lease,
                        WriteSet {
                            review_id: review,
                            ..WriteSet::default()
                        },
                    )
                    .await
            }
            .in_current_span(),
        );
        Ok(self.report_after_start(user).await)
    }

    test_visible! {
    #[tracing::instrument(skip_all, fields(source = self.workspace_source.as_ref(), %review), err)]
    pub(super) async fn write_tracker(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        control: &JobControl,
    ) -> Result<usize> {
        // A write resumed or adopted after the flag went off writes nothing.
        self.check_rolled_out(user).await?;
        let rows: Vec<_> = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?
            .into_iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.review_id == Some(review)
                    && row.status != ImportStatus::Discarded
            })
            .collect();
        let mut failed = 0;
        let team = self.repo.user_team_id(user).await?;
        // Groups precede tasks. Stable identities heal a crash between entity
        // creation and the ledger update without creating a second object.
        for groups in [true, false] {
            for row in rows
                .iter()
                .filter(|row| row.status == ImportStatus::Importing)
            {
                if control.reason().is_some() {
                    return Ok(failed);
                }
                let meta: TrackerMeta = serde_json::from_value(row.metadata.clone())?;
                if matches!(meta.object, TrackerObject::Group(_)) != groups {
                    continue;
                }
                if let Err(error) = self
                    .write_tracker_object(user, row, &meta, team, control)
                    .await
                {
                    tracing::warn!(error = ?error, "tracker object was not imported");
                    failed += 1;
                    let failure =
                        super::notion_workspace::failure_text(&error, self.workspace_source);
                    if !self.fail_row(user, row.id, &failure, control).await? {
                        return Ok(failed);
                    }
                }
                self.notify(user).await;
            }
        }
        // A task remains importing until its links are applied. The marker
        // distinguishes our creations from teammate copies, which we never edit.
        let current = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?;
        let ids: Vec<_> = current
            .iter()
            .filter(|row| row.user_id == user.as_ref() && row.review_id == Some(review))
            .map(|row| row.id)
            .collect();
        let written = self.repo.written(user, &ids).await?;
        let task_ids: HashMap<_, _> = written
            .iter()
            .filter(|object| object.kind == WrittenKind::Task)
            .map(|object| (object.import_id, object.macro_id))
            .collect();
        // Only finished objects used by this write's relationships need a
        // lifecycle read. Older unrelated imports must not become new failures.
        let referenced: HashSet<String> = current
            .iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.review_id == Some(review)
                    && row.status == ImportStatus::Importing
                    && row.waiting_on.is_none()
            })
            .filter_map(|row| serde_json::from_value::<TrackerMeta>(row.metadata.clone()).ok())
            .flat_map(|meta| match meta.object {
                TrackerObject::Issue(issue) => issue
                    .group
                    .as_ref()
                    .or(issue.team.as_ref())
                    .map(plan::group_key)
                    .into_iter()
                    .chain(
                        issue
                            .parent
                            .as_ref()
                            .map(|parent| parent.as_str().to_string()),
                    )
                    .collect::<Vec<_>>(),
                TrackerObject::Group(_) => Vec::new(),
            })
            .collect();
        let mut targets = HashMap::new();
        for row in current
            .iter()
            .filter(|row| row.user_id == user.as_ref() && referenced.contains(&row.foreign_id))
        {
            let id = if row.status == ImportStatus::Imported {
                if !super::lifecycle::live_for_write(&self.repo, self.creator.as_ref(), user, row)
                    .await?
                {
                    failed += 1;
                    continue;
                }
                row.entity_id
                    .as_deref()
                    .and_then(|id| id.parse::<Uuid>().ok())
            } else if row.review_id == Some(review) && row.status == ImportStatus::Importing {
                task_ids.get(&row.id).copied()
            } else {
                None
            };
            if let Some(id) = id {
                targets.insert(row.foreign_id.clone(), id);
            }
        }
        for row in current.iter().filter(|row| {
            row.user_id == user.as_ref()
                && row.review_id == Some(review)
                && row.status == ImportStatus::Importing
                && row.waiting_on.is_none()
        }) {
            if control.reason().is_some() {
                return Ok(failed);
            }
            let Some(id) = task_ids.get(&row.id).copied() else {
                continue;
            };
            let meta: TrackerMeta = serde_json::from_value(row.metadata.clone())?;
            let TrackerObject::Issue(issue) = meta.object else {
                continue;
            };
            let group_key = issue
                .group
                .as_ref()
                .or(issue.team.as_ref())
                .map(plan::group_key);
            let dependency_missing = [
                group_key.as_deref(),
                issue.parent.as_ref().map(|parent| parent.as_str()),
            ]
            .into_iter()
            .flatten()
            .any(|key| {
                !targets.contains_key(key)
                    && current.iter().any(|parent| {
                        parent.foreign_id == key
                            && parent.user_id == user.as_ref()
                            && parent.review_id == Some(review)
                            && parent.status != ImportStatus::Discarded
                            && serde_json::from_value::<TrackerMeta>(parent.metadata.clone())
                                .is_ok_and(|meta| meta.plan.decision == Some(NotionDecision::Copy))
                    })
            });
            if dependency_missing {
                failed += 1;
                if !self.fail_row(user, row.id, "Its selected project or parent has not finished importing. Plan again to retry its relationship.", control).await? {
                    return Ok(failed);
                }
                continue;
            }
            let relations = TrackerTaskRelations {
                project: group_key
                    .as_ref()
                    .and_then(|group| targets.get(group))
                    .copied(),
                parent: issue
                    .parent
                    .as_ref()
                    .and_then(|parent| targets.get(parent.as_str()))
                    .copied(),
                labels: issue.labels,
            };
            let enriched = async {
                self.creator.link_tracker_task(user, id, &relations).await?;
                if meta.plan.shared && team.is_some() {
                    self.creator
                        .share_with_team(user, SharedEntity::Document(id))
                        .await?;
                }
                anyhow::Ok(())
            }
            .await;
            match enriched {
                Ok(()) => {
                    self.repo
                        .mark_imported(
                            user,
                            row.id,
                            &id.to_string(),
                            "task",
                            team.filter(|_| meta.plan.shared),
                        )
                        .await?;
                }
                Err(error) => {
                    tracing::warn!(error = ?error, "tracker task was not imported");
                    failed += 1;
                    let failure = super::notion_workspace::failure_text(
                        &ImportError::Other(error),
                        self.workspace_source,
                    );
                    if !self.fail_row(user, row.id, &failure, control).await? {
                        return Ok(failed);
                    }
                }
            }
        }
        Ok(failed)
    }
    }

    async fn write_tracker_object(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        meta: &TrackerMeta,
        team: Option<Uuid>,
        control: &JobControl,
    ) -> Result<()> {
        if meta.plan.shared
            && let Some(team) = team
        {
            let resolved = claim::resolve(
                || async {
                    if control.reason().is_some() {
                        return Err(ImportError::NotReady("The import stopped."));
                    }
                    super::lifecycle::claim_team_object(
                        &self.repo,
                        self.creator.as_ref(),
                        user,
                        row.id,
                        team,
                        true,
                    )
                    .await
                },
                |holder| self.repo.wait_on(user, row.id, holder),
            )
            .await?;
            match resolved {
                TeamClaim::Linked {
                    entity_id,
                    entity_type,
                } => {
                    self.repo
                        .mark_imported(user, row.id, &entity_id, &entity_type, None)
                        .await?;
                    if matches!(meta.object, TrackerObject::Issue(_)) {
                        self.repo.clear_task_notices(user, row.id).await?;
                    }
                    return Ok(());
                }
                TeamClaim::Waiting { .. } => return Ok(()),
                TeamClaim::Held | TeamClaim::Free => {}
            }
        }
        let visibility = ImportVisibility::from_shared(meta.plan.shared);
        let id = values::target_id(row.id);
        match &meta.object {
            TrackerObject::Group(group) => {
                let project = self
                    .creator
                    .create_tracker_project(
                        user,
                        id,
                        &group.title,
                        &values::group_body(group),
                        visibility,
                    )
                    .await?;
                self.repo
                    .mark_imported(
                        user,
                        row.id,
                        &project.to_string(),
                        "initiative",
                        team.filter(|_| meta.plan.shared),
                    )
                    .await?;
            }
            TrackerObject::Issue(issue) => {
                let created = self
                    .creator
                    .create_tracker_task(
                        user,
                        id,
                        &issue.title,
                        &values::task_body(issue),
                        &values::properties(issue),
                        issue.dates.map(|dates| SourceDates {
                            created: dates.created,
                            last_edited: dates.updated,
                        }),
                        visibility,
                    )
                    .await?;
                if let Some(notice) = created.notice {
                    self.repo
                        .record_task_notice(user, row.id, id, notice)
                        .await?;
                }
                self.repo
                    .record_written(user, &[WrittenObject::own(row.id, WrittenKind::Task, id)])
                    .await?;
                if meta.plan.shared {
                    self.repo.clear_task_notices(user, row.id).await?;
                }
            }
        }
        Ok(())
    }
}
