//! CRM planning and writes, shared by the HubSpot and Attio importers. Each
//! source reads its own inventory and converts it into a [`plan::CrmInventory`];
//! from there planning and writing are the same. Deterministic: there is no
//! decision model; every object Macro CRM can hold is copied, and what it
//! cannot hold is counted as a loss. The shared workspace engine owns jobs,
//! leases, approval, cancellation, adoption and session notifications.

use std::collections::{HashMap, HashSet};

use connectors::McpConnectionsService;
use import_notion::domain::ports::NotionConnections;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use strum::IntoEnumIterator;
use tracing::Instrument;
use uuid::Uuid;

use super::ImportServiceImpl;
use super::tracker_workspace::claim;
use super::workspace::run::JobControl;
use crate::domain::models::{
    CrmLoss, CrmLossCount, CrmReport, ImportEntity, ImportKind, ImportSource, ImportStatus,
    NotionPlanItem, ScanCounts, TeamClaim, WrittenKind, WrittenObject,
};
use crate::domain::ports::{
    CanonicalImportRepo, CrmContended, CrmCreateRequest, CrmCreated, CrmImportWriter, CrmMatch,
    CrmRecordKind, CrmRequested, CrmResolved, CrmTarget, DealOutcome, EntityCreator, HeldClaim,
    HeldWrite, ImportError, ImportRepo, NewCrmContact, NewDealEntry, NotionPlanRepo, NotionRunRepo,
    Result, SlackWorkspaceSource, WorkspaceWriter, WrittenObjects,
};

pub(in crate::domain::service) mod plan;
#[cfg(test)]
mod test;

/// Whether the source connection a CRM plan was read through still stands,
/// run as the last step before its rows are staged.
#[async_trait::async_trait]
pub(in crate::domain::service) trait StagingCheck: Send + Sync {
    /// Fails when what was read may no longer be the user's to import.
    async fn still_current(&self) -> Result<()>;
}

/// A source's staging check, when it has one.
pub(in crate::domain::service) type BoxedStagingCheck = Box<dyn StagingCheck>;

/// The ledger kinds one CRM source stages, by role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::domain::service) struct CrmKinds {
    pub source: ImportSource,
    pub pipeline: ImportKind,
    pub company: ImportKind,
    pub contact: ImportKind,
    pub deal: ImportKind,
}

impl CrmKinds {
    pub(in crate::domain::service) const HUBSPOT: Self = Self {
        source: ImportSource::Hubspot,
        pipeline: ImportKind::HubspotPipeline,
        company: ImportKind::HubspotCompany,
        contact: ImportKind::HubspotContact,
        deal: ImportKind::HubspotDeal,
    };

    pub(in crate::domain::service) const ATTIO: Self = Self {
        source: ImportSource::Attio,
        pipeline: ImportKind::AttioPipeline,
        company: ImportKind::AttioCompany,
        contact: ImportKind::AttioPerson,
        deal: ImportKind::AttioDeal,
    };

    /// Kinds in write order: what a later kind links to is written first.
    fn write_order(self) -> [ImportKind; 4] {
        [self.pipeline, self.company, self.contact, self.deal]
    }
}

/// What one planned CRM object becomes. Writing never reads the source
/// again, so the approved review is exactly what is written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub(in crate::domain::service) enum CrmObject {
    /// A deal pipeline: a company-tracking Sales pipeline with these stages.
    Pipeline {
        /// Stage labels in order.
        stages: Vec<String>,
    },
    /// A company, keyed by its domain when CRM accepts one.
    Company {
        /// The CRM domain.
        domain: Option<String>,
    },
    /// A contact.
    Contact {
        /// Addresses, primary first, lowercased.
        emails: Vec<String>,
        /// The plan key of its company.
        company: Option<String>,
    },
    /// A deal, an entry of its pipeline.
    Deal(Box<DealPlan>),
}

impl CrmObject {
    /// Whether nothing but its create receipt finds its record again: a
    /// pipeline, a company with no domain or a contact with no address. A
    /// deal is found by its link.
    fn keyless(&self) -> bool {
        match self {
            Self::Pipeline { .. } => true,
            Self::Company { domain } => domain.is_none(),
            Self::Contact { emails, .. } => emails.is_empty(),
            Self::Deal(_) => false,
        }
    }

    /// The Macro entity type the object becomes, as the ledger records it.
    fn entity_type(&self) -> &'static str {
        match self {
            Self::Pipeline { .. } => "crm_pipeline",
            Self::Company { .. } => "crm_company",
            Self::Contact { .. } => "crm_contact",
            Self::Deal(_) => "database_row",
        }
    }
}

/// A deal's entry, as planned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct DealPlan {
    /// The plan key of its pipeline.
    pub pipeline: String,
    /// The plan key of the company it tracks.
    pub company: String,
    /// Stage label.
    pub stage: Option<String>,
    /// Outcome from the stage.
    pub outcome: DealOutcome,
    /// Amount, when its currency is supported.
    pub amount: Option<f64>,
    /// Currency code.
    pub currency: Option<String>,
    /// `YYYY-MM-DD`.
    pub close_date: Option<String>,
    /// The owning team member's Macro user id.
    pub owner: Option<String>,
}

/// Facts about the whole plan, kept on its first row.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct PlanSummary {
    /// Source owners named by planned records.
    pub owners: u32,
    /// Of those, matched to a team member.
    pub owners_matched: u32,
    /// Source-defined properties or attributes, as `object.name`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_properties: Vec<String>,
}

/// A CRM ledger row's metadata. `title`, `url`, `plan` and `warnings` are
/// the shared report's fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct CrmMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub title: String,
    pub url: Option<String>,
    pub plan: NotionPlanItem,
    pub object: CrmObject,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub losses: Vec<CrmLoss>,
    /// Named apart from the shared report's text `summary`. Its stored name
    /// predates Attio and stays.
    #[serde(
        default,
        rename = "hubspotSummary",
        skip_serializing_if = "Option::is_none"
    )]
    pub summary: Option<PlanSummary>,
    /// The CRM team the plan was staged for, which the write must still be
    /// in. Absent on rows an older build staged, which are refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<Uuid>,
}

/// Whether a CRM plan row names the team it was staged for. A row an older
/// build staged names none and is refused, at approval and again by the
/// writer for a write already approved.
pub(super) fn names_team(row: &ImportEntity) -> bool {
    serde_json::from_value::<CrmMeta>(row.metadata.clone()).is_ok_and(|meta| meta.team.is_some())
}

/// What a write links objects to, kept across its phases.
struct Known {
    /// Earlier phases' records and earlier imports', by plan key.
    targets: HashMap<String, Uuid>,
    /// Records a stopped write made, by ledger row.
    earlier: HashMap<Uuid, Uuid>,
    /// Each company's entries per pipeline, by their deal link, read once
    /// per write.
    deal_entries: HashMap<(Uuid, Uuid), HashMap<DealLink, Uuid>>,
    /// Plan keys of objects the owner left out of this review.
    left_out: HashSet<String>,
    /// The source being written, which decides how deal links compare.
    kinds: CrmKinds,
}

/// The CRM writer, for hosts that wired one.
const NOT_AVAILABLE: ImportError = ImportError::NotReady("CRM imports are not available here.");

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    /// The CRM writer every CRM source writes through.
    fn crm_writer(&self) -> Result<std::sync::Arc<dyn CrmImportWriter>> {
        self.crm_writer.clone().ok_or(NOT_AVAILABLE)
    }

    /// Refuse before a run starts when the user may not write the team's CRM
    /// or has not connected this source, so neither leaves a failed import.
    pub(super) async fn check_crm_access(&self, user: &MacroUserIdStr<'static>) -> Result<()> {
        self.check_rolled_out(user).await?;
        self.crm_writer()?
            .crm_team(user)
            .await?
            .ok_or(ImportError::CrmAccessRequired)?;
        match self.workspace_source {
            ImportSource::Hubspot => self.check_hubspot_connected(user).await,
            ImportSource::Attio => self.check_attio_connected(user).await,
            ImportSource::Linear
            | ImportSource::Jira
            | ImportSource::Asana
            | ImportSource::Notion
            | ImportSource::Slack
            | ImportSource::Clickup => Err(NOT_AVAILABLE),
        }
    }

    /// Plan a CRM import from what `read` returns: it reads the source
    /// through `progress` and converts it into a CRM inventory.
    pub(super) async fn plan_crm<Read>(
        &self,
        user: &MacroUserIdStr<'static>,
        control: &JobControl,
        kinds: CrmKinds,
        read: impl FnOnce(tokio::sync::watch::Sender<ScanCounts>) -> Read,
    ) -> Result<()>
    where
        Read: Future<Output = Result<(plan::CrmInventory, Option<BoxedStagingCheck>)>>,
    {
        self.check_rolled_out(user).await?;
        let writer = self.crm_writer()?;
        let team = writer
            .crm_team(user)
            .await?
            .ok_or(ImportError::CrmAccessRequired)?;
        let (counts, scanned) = tokio::sync::watch::channel(ScanCounts::default());
        let (found, ()) = tokio::join!(
            read(counts),
            super::workspace::scan::record_scan(&self.repo, user, scanned, self.workspace_source)
        );
        let (found, staging_check) = found?;
        if control.reason().is_some() {
            return Ok(());
        }
        let mut rows = plan::rows(&found, kinds, &team, writer.as_ref())?;
        tracing::Span::current().record("rows", rows.len());
        let copies = super::lifecycle::team_copies(
            &self.repo,
            self.creator.as_ref(),
            user,
            &rows
                .iter()
                .map(|row| row.foreign_id.clone())
                .collect::<Vec<_>>(),
        )
        .instrument(tracing::info_span!("import.crm.plan.team_copies"))
        .await?;
        plan::link_existing(&mut rows, &copies)?;
        async {
            super::lifecycle::prepare_replace(
                &self.repo,
                self.creator.as_ref(),
                user,
                self.workspace_source,
                &rows,
            )
            .await?;
            // Last await before the rows are staged: what was read must still
            // come from the user's connection, after every ledger lookup.
            if let Some(check) = staging_check {
                check
                    .still_current()
                    .instrument(tracing::info_span!("import.crm.plan.connection_check"))
                    .await?;
            }
            self.repo
                .replace_plan(user, self.workspace_source, &rows)
                .await
        }
        .instrument(tracing::info_span!("import.crm.plan.stage"))
        .await?;
        self.notify(user).await;
        Ok(())
    }

    #[tracing::instrument(name = "import.crm.write", skip_all, fields(source = kinds.source.as_ref(), %review, written, failed), err)]
    pub(super) async fn write_crm(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        control: &JobControl,
        kinds: CrmKinds,
    ) -> Result<usize> {
        // Every write enters here (approved, resumed, adopted or newly
        // scheduled), so a source whose rollout went off writes nothing.
        self.check_rolled_out(user).await?;
        let writer = self.crm_writer()?;
        let current = self.repo.user_team_id(user).await?;
        // One read of the ledger serves every phase: each phase adds the
        // records it writes, so later phases link to them.
        let rows = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?;
        let todo: Vec<&ImportEntity> = rows
            .iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.review_id == Some(review)
                    && row.status == ImportStatus::Importing
                    && row.waiting_on.is_none()
            })
            .collect();
        // A row a build from before team-bound plans staged names no team
        // to write it into: the approval refused it, and the write counts it
        // among its failures. One still importing (approved by that build)
        // is refused here, before anything is claimed.
        let planned_before = ImportError::CrmPlannedBeforeUpgrade.to_string();
        let mut failed = rows
            .iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.review_id == Some(review)
                    && row.status == ImportStatus::Staged
                    && row.last_error.as_deref() == Some(planned_before.as_str())
            })
            .count();
        let (todo, untargeted): (Vec<&ImportEntity>, Vec<&ImportEntity>) =
            todo.into_iter().partition(|row| names_team(row));
        match self
            .refuse_crm_rows(
                user,
                &untargeted,
                ImportError::CrmPlannedBeforeUpgrade,
                control,
            )
            .await?
        {
            Some(refused) => failed += refused,
            None => return Ok(failed),
        }
        // The plan is written into the team it was reviewed for, never the
        // one the user is in now: a user who moved since gets every object
        // refused before anything is claimed or asked of CRM.
        let expected = todo.iter().find_map(|row| {
            serde_json::from_value::<CrmMeta>(row.metadata.clone())
                .ok()?
                .team
        });
        if expected.is_some() && current != expected {
            if let Some(refused) = self
                .refuse_crm_rows(user, &todo, ImportError::CrmTeamChanged, control)
                .await?
            {
                failed += refused;
            }
            let span = tracing::Span::current();
            span.record("written", 0);
            span.record("failed", failed);
            return Ok(failed);
        }
        let team = expected;
        // Records a stopped write already made, read once for the whole write.
        let ids: Vec<Uuid> = todo.iter().map(|row| row.id).collect();
        let earlier: HashMap<Uuid, Uuid> = self
            .repo
            .written(user, &ids)
            .await?
            .into_iter()
            .filter(|object| object.kind == WrittenKind::CrmRecord)
            .map(|object| (object.import_id, object.macro_id))
            .collect();
        // A build from before CRM create receipts may have held this run and
        // made a keyless object without recording it: nothing could find
        // that record again, so the object is not made a second time. One
        // whose record this import journaled is reused as usual.
        let todo = if control.unreceipted {
            let (unsure, todo): (Vec<&ImportEntity>, Vec<&ImportEntity>) =
                todo.into_iter().partition(|row| {
                    !earlier.contains_key(&row.id)
                        && serde_json::from_value::<CrmMeta>(row.metadata.clone())
                            .is_ok_and(|meta| meta.object.keyless())
                });
            match self
                .refuse_crm_rows(user, &unsure, ImportError::CrmStartedBeforeUpgrade, control)
                .await?
            {
                Some(refused) => failed += refused,
                None => return Ok(failed),
            }
            todo
        } else {
            todo
        };
        let mut known = Known {
            // Records earlier imports made.
            targets: rows
                .iter()
                .filter(|row| row.user_id == user.as_ref() && row.status == ImportStatus::Imported)
                .filter_map(|row| {
                    Some((
                        row.foreign_id.clone(),
                        row.entity_id.as_deref()?.parse().ok()?,
                    ))
                })
                .collect(),
            earlier,
            deal_entries: HashMap::new(),
            left_out: rows
                .iter()
                .filter(|row| {
                    row.user_id == user.as_ref()
                        && row.review_id == Some(review)
                        && row.status == ImportStatus::Discarded
                })
                .map(|row| row.foreign_id.clone())
                .collect(),
            kinds,
        };
        let mut written = 0;
        for kind in kinds.write_order() {
            let span = tracing::info_span!(
                "import.crm.write.phase",
                kind = kind.as_ref(),
                objects = tracing::field::Empty,
                written = tracing::field::Empty,
                failed = tracing::field::Empty
            );
            let phase = async {
                let objects: Vec<&ImportEntity> = todo
                    .iter()
                    .copied()
                    .filter(|row| row.kind == kind)
                    .collect();
                tracing::Span::current().record("objects", objects.len());
                let mut phase_failed = 0;
                let mut phase_written = 0;
                for row in objects {
                    if control.reason().is_some() {
                        return Ok::<_, ImportError>(phase_failed);
                    }
                    let result = self
                        .write_crm_object(user, row, team, &mut known, writer.as_ref(), control)
                        .await;
                    match result {
                        Ok(Some(id)) => {
                            written += 1;
                            phase_written += 1;
                            known.targets.insert(row.foreign_id.clone(), id);
                        }
                        Ok(None) => {}
                        // Cut short by shutdown: the row stays importing for
                        // the process that adopts the run.
                        Err(_) if control.handed_over() => return Ok(phase_failed),
                        Err(error) => {
                            phase_failed += 1;
                            let failed = match self
                                .repo
                                .fail_held(user, row.id, &error.to_string(), control.lease())
                                .await
                            {
                                Ok(failed) => failed,
                                // Its failure could not be recorded either:
                                // the row stays importing for a retry, and
                                // the rest of the import goes on.
                                Err(ImportError::LedgerBusy) => {
                                    tracing::warn!(
                                        error.kind = "busy",
                                        "a CRM object's failure was not recorded"
                                    );
                                    HeldWrite::Skipped
                                }
                                Err(error) => return Err(error),
                            };
                            if failed == HeldWrite::LeaseLost {
                                control.lose_lease();
                                return Ok(phase_failed);
                            }
                        }
                    }
                    self.notify(user).await;
                }
                tracing::Span::current().record("failed", phase_failed);
                tracing::Span::current().record("written", phase_written);
                Ok(phase_failed)
            };
            failed += phase.instrument(span).await?;
            if control.reason().is_some() {
                break;
            }
        }
        let span = tracing::Span::current();
        span.record("written", written);
        span.record("failed", failed);
        Ok(failed)
    }

    /// Fail `rows` with `reason` before anything of theirs is claimed or asked
    /// of CRM, fenced like any row failure so a job whose run was adopted
    /// meanwhile never stages its successor's rows. Returns how many were
    /// refused, or `None` once the job stops: its lease is gone, or a row
    /// stayed locked past the bound and the run was handed over.
    async fn refuse_crm_rows(
        &self,
        user: &MacroUserIdStr<'static>,
        rows: &[&ImportEntity],
        reason: ImportError,
        control: &JobControl,
    ) -> Result<Option<usize>> {
        if rows.is_empty() {
            return Ok(Some(0));
        }
        let message = reason.to_string();
        let mut busy = false;
        for row in rows {
            match self
                .repo
                .fail_held(user, row.id, &message, control.lease())
                .await
            {
                Ok(HeldWrite::LeaseLost) => {
                    control.lose_lease();
                    return Ok(None);
                }
                Ok(_) => {}
                // A row held past the bound stays importing, and the rest
                // are still refused. Its reason is not recorded yet, so the
                // write must not settle it: the run goes to a later process.
                Err(ImportError::LedgerBusy) => {
                    tracing::warn!(
                        import_id = %row.id,
                        "a refused CRM object's ledger row stayed busy"
                    );
                    busy = true;
                }
                Err(error) => return Err(error),
            }
        }
        self.notify(user).await;
        tracing::warn!(
            error.kind = crm_error_kind(&reason),
            refused = rows.len(),
            busy,
            "CRM objects were refused before they were written"
        );
        if busy {
            control.hand_over_busy();
            return Ok(None);
        }
        Ok(Some(rows.len()))
    }

    /// Write one CRM object. Its span records the outcome, and for a failure
    /// only its kind: CRM's messages can quote the object's name, address or
    /// stages.
    #[tracing::instrument(
        name = "import.crm.write_object",
        skip_all,
        fields(entity_id = %row.id, kind = ?row.kind, team_id = ?team, request_id = tracing::field::Empty, outcome = tracing::field::Empty)
    )]
    async fn write_crm_object(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        team: Option<Uuid>,
        known: &mut Known,
        writer: &dyn CrmImportWriter,
        control: &JobControl,
    ) -> Result<Option<Uuid>> {
        let written = self
            .write_crm_object_traced(user, row, team, known, writer, control)
            .await;
        let span = tracing::Span::current();
        match &written {
            Ok((_, outcome)) => span.record("outcome", outcome.as_ref()),
            Err(ImportError::CrmRecordUnavailable) => span.record("outcome", "unavailable"),
            Err(error) => {
                tracing::error!(
                    error.kind = crm_error_kind(error),
                    "the CRM object was not written"
                );
                span.record("outcome", "failed")
            }
        };
        written.map(|(id, _)| id)
    }

    async fn write_crm_object_traced(
        &self,
        user: &MacroUserIdStr<'static>,
        row: &ImportEntity,
        team: Option<Uuid>,
        known: &mut Known,
        writer: &dyn CrmImportWriter,
        control: &JobControl,
    ) -> Result<(Option<Uuid>, WriteOutcome)> {
        let meta: CrmMeta = serde_json::from_value(row.metadata.clone())?;
        let team = team.ok_or(ImportError::CrmAccessRequired)?;
        if meta.team != Some(team) {
            return Err(ImportError::CrmTeamChanged);
        }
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
                // The teammate's copy is read through CRM: a merged record
                // links its survivor, and one that is gone is reported
                // unavailable, never written again, since a copy hidden from
                // this user may still be live.
                let linked = entity_id
                    .parse()
                    .map_err(|_| ImportError::NotReady("The team's copy is not a CRM record."))?;
                let id = self
                    .recorded_now(user, team, &meta, linked, &mut known.targets, writer)
                    .await?;
                // A row that left importing meanwhile is not this write's to
                // link, so nothing may be filed under it.
                let linked = HeldClaim {
                    team: None,
                    lease: control.lease(),
                };
                let marked = self
                    .repo
                    .mark_held_imported(user, row.id, &id.to_string(), &entity_type, linked)
                    .await?;
                return Ok(match marked {
                    HeldWrite::Done(finish) => {
                        self.notify_released(&finish.released).await;
                        (Some(id), WriteOutcome::Linked)
                    }
                    HeldWrite::Skipped => (None, WriteOutcome::FencedOut),
                    HeldWrite::LeaseLost => {
                        control.lose_lease();
                        (None, WriteOutcome::FencedOut)
                    }
                });
            }
            TeamClaim::Waiting { .. } => return Ok((None, WriteOutcome::Waiting)),
            TeamClaim::Held | TeamClaim::Free => {}
        }
        // Every ledger update below holds only while this write still holds
        // the claim and its run's lease: a teammate who took the claim over
        // finishes the object alone, and this write files nothing under it.
        let held = HeldClaim {
            team: Some(team),
            lease: control.lease(),
        };
        // A record created before a crash is reused as CRM holds it now,
        // never created again.
        let (id, outcome) = match known.earlier.get(&row.id).copied() {
            Some(id) => (
                self.recorded_now(user, team, &meta, id, &mut known.targets, writer)
                    .await?,
                WriteOutcome::Journaled,
            ),
            None => {
                // The same object in the same team always asks CRM with the
                // same request, so a create whose answer was lost, by this
                // write or a teammate's, is found again rather than repeated.
                let request =
                    CrmCreateRequest::for_object(team, self.workspace_source, &row.foreign_id);
                tracing::Span::current()
                    .record("request_id", tracing::field::display(request.as_uuid()));
                let (id, outcome) = self
                    .find_or_create(user, &meta, &link(row, &meta), request, known, writer)
                    .await?;
                if outcome.own() {
                    let journaled = self
                        .repo
                        .record_held_written(
                            user,
                            &WrittenObject::own(row.id, WrittenKind::CrmRecord, id),
                            held,
                        )
                        .await?;
                    match journaled {
                        HeldWrite::Done(()) => {}
                        HeldWrite::Skipped => return Ok((None, WriteOutcome::FencedOut)),
                        HeldWrite::LeaseLost => {
                            control.lose_lease();
                            return Ok((None, WriteOutcome::FencedOut));
                        }
                    }
                }
                (id, outcome)
            }
        };
        // The record stays journaled when its row left importing meanwhile
        // or the claim was lost, so a later write reconciles it; this one
        // does not file under it.
        let marked = self
            .repo
            .mark_held_imported(
                user,
                row.id,
                &id.to_string(),
                meta.object.entity_type(),
                held,
            )
            .await?;
        match marked {
            HeldWrite::Done(finish) => {
                self.notify_released(&finish.released).await;
                Ok((Some(id), outcome))
            }
            HeldWrite::Skipped => Ok((None, WriteOutcome::FencedOut)),
            HeldWrite::LeaseLost => {
                control.lose_lease();
                Ok((None, WriteOutcome::FencedOut))
            }
        }
    }

    /// What CRM record `id`, recorded for this object without a request (a
    /// stopped write's marker, a teammate's link), is now: its merge
    /// survivor, else [`ImportError::CrmRecordUnavailable`] once it is gone.
    async fn recorded_now(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        meta: &CrmMeta,
        id: Uuid,
        targets: &mut HashMap<String, Uuid>,
        writer: &dyn CrmImportWriter,
    ) -> Result<Uuid> {
        let target = match &meta.object {
            CrmObject::Pipeline { .. } => CrmTarget::Pipeline(id),
            CrmObject::Company { .. } => CrmTarget::Company(id),
            CrmObject::Contact { .. } => CrmTarget::Contact(id),
            CrmObject::Deal(deal) => CrmTarget::DealEntry {
                pipeline: self
                    .recorded_pipeline(user, team, &deal.pipeline, targets)
                    .await?,
                entry: id,
            },
        };
        match writer.resolve(user, team, target).await? {
            CrmResolved::Live(now) => Ok(now),
            CrmResolved::Unavailable => Err(ImportError::CrmRecordUnavailable),
            CrmResolved::TeamChanged => Err(ImportError::CrmTeamChanged),
        }
    }

    /// The pipeline a recorded deal entry was made in: the one this import
    /// took for `key`, else `team`'s copy of it, which may since have gone
    /// (its entry is then unavailable, not waiting for an import).
    async fn recorded_pipeline(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        key: &str,
        targets: &mut HashMap<String, Uuid>,
    ) -> Result<Uuid> {
        if let Some(pipeline) = self.linked_target(user, key, targets).await? {
            return Ok(pipeline);
        }
        let copy = self
            .repo
            .team_copies(user, &[key.to_owned()])
            .await?
            .into_iter()
            .filter(|copy| copy.status == ImportStatus::Imported && copy.team_id == Some(team))
            .find_map(|copy| copy.entity_id?.parse().ok());
        if let Some(pipeline) = copy {
            return Ok(pipeline);
        }
        // The copies are read in the user's current team: one who left the
        // staged team meanwhile finds none there, a team change.
        if self.repo.user_team_id(user).await? != Some(team) {
            return Err(ImportError::CrmTeamChanged);
        }
        Err(ImportError::NotReady(
            "Its pipeline has not been imported. Plan again to retry this deal.",
        ))
    }

    /// The CRM record `key` became. One a teammate's write linked after this
    /// write read the ledger is read again, so it is not reported missing.
    async fn linked_target(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &str,
        targets: &mut HashMap<String, Uuid>,
    ) -> Result<Option<Uuid>> {
        if let Some(target) = targets.get(key) {
            return Ok(Some(*target));
        }
        let Some(row) = self
            .repo
            .get_own_by_foreign_id(user, self.workspace_source, key)
            .await?
        else {
            return Ok(None);
        };
        let target = (row.status == ImportStatus::Imported)
            .then_some(row.entity_id)
            .flatten()
            .and_then(|id| id.parse().ok());
        if let Some(target) = target {
            targets.insert(key.to_owned(), target);
        }
        Ok(target)
    }

    /// The CRM record for one object, and how it was found: what its request
    /// made before (a company, contact or deal entry, asked first; a
    /// pipeline's create returns its own replay), else an existing record by
    /// its natural key (the domain, the primary address, the deal's link),
    /// else a new one.
    async fn find_or_create(
        &self,
        user: &MacroUserIdStr<'static>,
        meta: &CrmMeta,
        link: &str,
        request: CrmCreateRequest,
        known: &mut Known,
        writer: &dyn CrmImportWriter,
    ) -> Result<(Uuid, WriteOutcome)> {
        let Known {
            targets,
            left_out,
            deal_entries,
            kinds,
            ..
        } = known;
        match &meta.object {
            CrmObject::Pipeline { stages } => made(
                writer
                    .create_deal_pipeline(user, &meta.title, stages, request)
                    .await?,
            ),
            CrmObject::Company { domain } => {
                // What the request made comes first: a company it made and the
                // user renamed or merged is still the one, and its domain may
                // since name another.
                match writer
                    .requested(user, CrmRecordKind::Company, request, None)
                    .await?
                {
                    CrmRequested::Made(id) | CrmRequested::Unfinished(id) => {
                        return Ok((id, WriteOutcome::Replayed));
                    }
                    CrmRequested::Unavailable => return Err(ImportError::CrmRecordUnavailable),
                    CrmRequested::TeamChanged => return Err(ImportError::CrmTeamChanged),
                    CrmRequested::Fresh => {}
                }
                if let Some(domain) = domain {
                    match writer
                        .company_by_domain(user, request.team(), domain)
                        .await?
                    {
                        CrmMatch::Existing(existing) => {
                            return Ok((existing, WriteOutcome::Matched));
                        }
                        CrmMatch::TeamChanged => return Err(ImportError::CrmTeamChanged),
                        CrmMatch::Missing => {}
                    }
                }
                made(
                    writer
                        .create_company(user, &meta.title, domain.as_deref(), request)
                        .await?,
                )
            }
            CrmObject::Contact { emails, company } => {
                // What the request made comes first: a contact it made but did
                // not finish (its further addresses) is finished by its id,
                // wherever it is filed now, never mistaken for another contact
                // holding the address and never resolved through its company.
                match writer
                    .requested(user, CrmRecordKind::Contact, request, None)
                    .await?
                {
                    CrmRequested::Made(id) => return Ok((id, WriteOutcome::Replayed)),
                    CrmRequested::Unavailable => return Err(ImportError::CrmRecordUnavailable),
                    CrmRequested::TeamChanged => return Err(ImportError::CrmTeamChanged),
                    CrmRequested::Unfinished(_) => {
                        let contact = NewCrmContact {
                            name: meta.title.clone(),
                            emails: emails.clone(),
                            company: None,
                        };
                        return made(writer.create_contact(user, &contact, request).await?);
                    }
                    CrmRequested::Fresh => {}
                }
                // Only the primary address identifies a contact: a further
                // address another contact holds must not merge the two.
                if let Some(primary) = emails.first() {
                    match writer
                        .contact_by_email(user, request.team(), primary)
                        .await?
                    {
                        CrmMatch::Existing(existing) => {
                            return Ok((existing, WriteOutcome::Matched));
                        }
                        CrmMatch::TeamChanged => return Err(ImportError::CrmTeamChanged),
                        CrmMatch::Missing => {}
                    }
                }
                let company = match company.as_deref() {
                    None => None,
                    // The owner left the company out: the contact stays
                    // without one, and the report counts it.
                    Some(key) if left_out.contains(key) => None,
                    Some(key) => Some(self.linked_target(user, key, targets).await?.ok_or(
                        ImportError::NotReady(
                            "Its company has not been imported. Plan again to retry this contact.",
                        ),
                    )?),
                };
                let contact = NewCrmContact {
                    name: meta.title.clone(),
                    emails: emails.clone(),
                    company,
                };
                made(writer.create_contact(user, &contact, request).await?)
            }
            CrmObject::Deal(deal) => {
                let pipeline = self
                    .linked_target(user, &deal.pipeline, targets)
                    .await?
                    .ok_or(ImportError::NotReady(
                        "Its pipeline has not been imported. Plan again to retry this deal.",
                    ))?;
                // What the request made comes first: it needs only the
                // pipeline, and stands even if a later review left the
                // deal's company out.
                match writer
                    .requested(user, CrmRecordKind::DealEntry, request, Some(pipeline))
                    .await?
                {
                    CrmRequested::Made(id) | CrmRequested::Unfinished(id) => {
                        return Ok((id, WriteOutcome::Replayed));
                    }
                    CrmRequested::Unavailable => return Err(ImportError::CrmRecordUnavailable),
                    CrmRequested::TeamChanged => return Err(ImportError::CrmTeamChanged),
                    CrmRequested::Fresh => {}
                }
                if left_out.contains(deal.company.as_str()) {
                    return Err(ImportError::NotReady(
                        "Its company was left out of the import, and a pipeline entry tracks a company.",
                    ));
                }
                let company = self
                    .linked_target(user, &deal.company, targets)
                    .await?
                    .ok_or(ImportError::NotReady(
                        "Its company has not been imported. Plan again to retry this deal.",
                    ))?;
                let entries = match deal_entries.entry((pipeline, company)) {
                    std::collections::hash_map::Entry::Occupied(known) => known.into_mut(),
                    std::collections::hash_map::Entry::Vacant(slot) => slot.insert(
                        writer
                            .deal_entries(user, pipeline, company)
                            .await?
                            .into_iter()
                            .map(|(link, entry)| (kinds.deal_link(&link), entry))
                            .collect(),
                    ),
                };
                if let Some(existing) = entries.get(&kinds.deal_link(link)) {
                    return Ok((*existing, WriteOutcome::Matched));
                }
                let entry = NewDealEntry {
                    company,
                    name: meta.title.clone(),
                    stage: deal.stage.clone(),
                    outcome: deal.outcome,
                    amount: deal.amount,
                    currency: deal.currency.clone(),
                    close_date: deal.close_date.clone(),
                    owner: deal.owner.clone(),
                    link: link.to_owned(),
                };
                let (added, outcome) = made(
                    writer
                        .add_deal_entry(user, pipeline, &entry, request)
                        .await?,
                )?;
                entries.insert(kinds.deal_link(link), added);
                Ok((added, outcome))
            }
        }
    }
}

/// The object's URL in its source, which a deal entry carries as its identity.
fn link(row: &ImportEntity, meta: &CrmMeta) -> String {
    meta.url.clone().unwrap_or_else(|| row.foreign_id.clone())
}

/// What identifies a deal entry by its source link, for one CRM source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum DealLink {
    /// A HubSpot record page, by path: HubSpot serves a portal from regional
    /// HTTPS hosts (`app.hubspot.com`, `app-eu1.hubspot.com`) and a plan may
    /// name either, while the path names the portal and the record.
    HubspotRecord(String),
    /// Any other link, exactly as the source gave it.
    Source(String),
}

impl CrmKinds {
    /// The identity of a deal entry's `link` for this source. Only a HubSpot
    /// import treats a record page on another regional host as the same
    /// deal, and only for an HTTPS record URL on the default port; every other
    /// link, including an opaque key, is kept whole.
    fn deal_link(self, link: &str) -> DealLink {
        if self.source == ImportSource::Hubspot
            && let Some(path) = hubspot_record_path(link)
        {
            return DealLink::HubspotRecord(path);
        }
        DealLink::Source(link.to_owned())
    }
}

/// The path of a HubSpot record page on one of its regional app hosts.
fn hubspot_record_path(link: &str) -> Option<String> {
    let url = url::Url::parse(link).ok()?;
    let host = url.host_str()?;
    let recognized = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && lazy_regex::regex_is_match!(r"^app(-[a-z0-9]+)?\.hubspot\.com$", host)
        && lazy_regex::regex_is_match!(
            r"^/contacts/[0-9]+/record/[0-9]+-[0-9]+/[0-9]+$",
            url.path()
        );
    recognized.then(|| url.path().to_owned())
}

/// The review card's section for one CRM source, from the current plan's
/// rows of that source.
pub(in crate::domain::service) fn report<'a>(
    review: Option<Uuid>,
    rows: impl IntoIterator<Item = &'a ImportEntity>,
    kinds: CrmKinds,
) -> Option<CrmReport> {
    let mut report = CrmReport::default();
    let mut losses: HashMap<CrmLoss, u32> = HashMap::new();
    let mut any = false;
    let rows: Vec<&ImportEntity> = rows
        .into_iter()
        .filter(|row| row.kind.source() == kinds.source)
        .collect();
    let left_out = left_out(review, rows.iter().copied(), kinds);
    for row in rows {
        let Ok(meta) = serde_json::from_value::<CrmMeta>(row.metadata.clone()) else {
            continue;
        };
        any = true;
        if row.kind == kinds.pipeline {
            report.pipelines += 1;
        } else if row.kind == kinds.company {
            report.companies += 1;
        } else if row.kind == kinds.contact {
            report.contacts += 1;
        } else if row.kind == kinds.deal {
            report.deals += 1;
        }
        // A teammate's copy counts from the plan on, not once it is linked;
        // one whose own write then failed is that review's failure.
        let failed = row.status == ImportStatus::Staged && row.last_error.is_some();
        if row.status != ImportStatus::Discarded && !failed && meta.plan.already_imported.is_some()
        {
            report.already_imported += 1;
        }
        for &loss in &meta.losses {
            *losses.entry(loss).or_default() += 1;
        }
        if without_company(row, &meta, &left_out) {
            *losses.entry(CrmLoss::ContactWithoutCompany).or_default() += 1;
        }
        if let Some(summary) = meta.summary {
            report.owners = summary.owners;
            report.owners_matched = summary.owners_matched;
            report.custom_properties = summary.custom_properties;
        }
    }
    report.losses = CrmLoss::iter()
        .filter_map(|loss| {
            Some(CrmLossCount {
                loss,
                count: *losses.get(&loss)?,
            })
        })
        .collect();
    any.then_some(report)
}

/// Companies the owner left out of `review`: their contacts are written
/// without them.
fn left_out<'a>(
    review: Option<Uuid>,
    rows: impl IntoIterator<Item = &'a ImportEntity>,
    kinds: CrmKinds,
) -> HashSet<&'a str> {
    rows.into_iter()
        .filter(|row| {
            row.kind == kinds.company
                && row.status == ImportStatus::Discarded
                && review.is_some()
                && row.review_id == review
        })
        .map(|row| row.foreign_id.as_str())
        .collect()
}

/// Whether a selected contact is planned without its company because the
/// owner left the company out. A contact whose write failed was not created,
/// so it is a failure, not a contact without its company.
fn without_company(row: &ImportEntity, meta: &CrmMeta, left_out: &HashSet<&str>) -> bool {
    let failed = row.status == ImportStatus::Staged && row.last_error.is_some();
    matches!(
        &meta.object,
        CrmObject::Contact { company: Some(company), .. } if left_out.contains(company.as_str())
    ) && row.status != ImportStatus::Discarded
        && !failed
}

/// Withdraws the planned [`CrmLoss::ContactWithoutCompany`] of each contact of
/// `review` that was imported without a record of its own (`created` holds the
/// rows whose CRM record this import created): the write matched it to an
/// existing contact or linked a teammate's, which keeps its company.
pub(in crate::domain::service) fn withdraw_kept_companies<'a>(
    report: &mut CrmReport,
    review: Option<Uuid>,
    rows: impl IntoIterator<Item = &'a ImportEntity>,
    created: &HashSet<Uuid>,
    kinds: CrmKinds,
) {
    let rows: Vec<&ImportEntity> = rows
        .into_iter()
        .filter(|row| row.kind.source() == kinds.source)
        .collect();
    let left_out = left_out(review, rows.iter().copied(), kinds);
    let kept = rows
        .iter()
        .filter(|row| {
            row.kind == kinds.contact
                && row.status == ImportStatus::Imported
                && review.is_some()
                && row.review_id == review
                && !created.contains(&row.id)
        })
        .filter(|row| {
            serde_json::from_value::<CrmMeta>(row.metadata.clone())
                .is_ok_and(|meta| without_company(row, &meta, &left_out))
        })
        .count();
    let kept = u32::try_from(kept).unwrap_or(u32::MAX);
    if let Some(loss) = report
        .losses
        .iter_mut()
        .find(|loss| loss.loss == CrmLoss::ContactWithoutCompany)
    {
        loss.count = loss.count.saturating_sub(kept);
    }
    report.losses.retain(|loss| loss.count > 0);
}

/// The record a CRM create got, and how; one the request made before and
/// the user deleted since is not made again.
fn made(created: CrmCreated) -> Result<(Uuid, WriteOutcome)> {
    match created {
        CrmCreated::Created(id) => Ok((id, WriteOutcome::Created)),
        CrmCreated::Replayed(id) => Ok((id, WriteOutcome::Replayed)),
        CrmCreated::Resumed(id) => Ok((id, WriteOutcome::Resumed)),
        CrmCreated::Matched(id) => Ok((id, WriteOutcome::Matched)),
        CrmCreated::Unavailable => Err(ImportError::CrmRecordUnavailable),
        CrmCreated::TeamChanged => Err(ImportError::CrmTeamChanged),
    }
}

/// How one CRM object's write ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum WriteOutcome {
    /// CRM made it now.
    Created,
    /// What the request made before, read ahead of any natural key.
    Replayed,
    /// A contact the request made but did not finish, finished now.
    Resumed,
    /// An existing record with the object's natural key.
    Matched,
    /// The record this write journaled before it stopped.
    Journaled,
    /// A teammate's copy, linked.
    Linked,
    /// Waiting on a teammate's write of it.
    Waiting,
    /// Left importing: the row left `importing`, a teammate took its claim
    /// over, or the run's lease lapsed, so this write filed nothing.
    FencedOut,
}

impl WriteOutcome {
    /// Whether the record is the import's own, so the ledger journals it.
    fn own(self) -> bool {
        matches!(
            self,
            WriteOutcome::Created | WriteOutcome::Replayed | WriteOutcome::Resumed
        )
    }
}

/// The kind of a failed CRM object write, for telemetry.
fn crm_error_kind(error: &ImportError) -> &'static str {
    match error {
        ImportError::CrmTeamChanged => "team_changed",
        ImportError::CrmStartedBeforeUpgrade => "started_before_upgrade",
        ImportError::CrmPlannedBeforeUpgrade => "planned_before_upgrade",
        ImportError::CrmRecordUnavailable => "unavailable",
        ImportError::LedgerBusy => "busy",
        ImportError::CrmAccessRequired => "crm_access",
        ImportError::NotReady(_) => "not_ready",
        ImportError::Other(error) if error.downcast_ref::<CrmContended>().is_some() => "contended",
        ImportError::Metadata(_) => "metadata",
        ImportError::Db(_) => "ledger",
        ImportError::Other(_) => "crm",
        _ => "other",
    }
}
