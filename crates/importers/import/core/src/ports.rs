//! Ports (traits) the import domain depends on.

use super::models::{
    AdoptedRun, CancelledRun, ImportEntity, ImportKind, ImportRun, ImportSource,
    ImportSourceBinding, ImportStatus, ImportTargetKey, ImportTargetKind, ImportTargetReservation,
    Initiator, NotionJob, ReviewedRun, RunErrorKind, RunStatus, ScanCounts, SlackConversationId,
    SlackConversationPage, SlackMemberPage, SlackUserPage, SlackWorkspaceId, TeamClaim,
    WrittenObject,
};
use agent_session_core::model::AgentSessionId;
use agent_session_core::notifications::PendingNotification;
use import_notion_core::model::{NotionId, NotionPage};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::time::Duration;
use thiserror::Error;
use uuid::Uuid;

/// Host database failures classified without exposing provider details.
#[derive(Debug, Clone, Copy, Error)]
pub enum DatabaseWriteFailure {
    /// A source-specific validation failure.
    #[error("the source schema was rejected")]
    InvalidSchema,
    /// A source destination no longer exists.
    #[error("the source database destination was not found")]
    NotFound,
    /// The owner cannot access this source destination.
    #[error("the source database destination is not permitted")]
    PermissionDenied,
    /// The original starter table was removed from a reserved database.
    #[error("the reserved database starter table is missing")]
    MissingStarterTable,
    /// The original title column was removed from a reserved database.
    #[error("the reserved database title column is missing")]
    MissingTitleColumn,
    /// Filing folder access must be checked again on the next run.
    #[error("the import folder is inaccessible; retry the import")]
    FolderUnavailable,
    /// A source version changed during its reservation.
    #[error("the source database changed during reservation")]
    Conflict,
    /// Service authentication failed for the entire request.
    #[error("database service authentication is unavailable; retry the import")]
    Authentication,
    /// Storage or the database service is unavailable for the run.
    #[error("the database service is unavailable; retry the import")]
    Unavailable,
}

impl DatabaseWriteFailure {
    /// Untyped Macro service errors are run-wide; explicit destination errors retain scope.
    pub fn from_backend(error: anyhow::Error) -> Self {
        error.downcast::<Self>().unwrap_or(Self::Unavailable)
    }
}

/// Errors surfaced by the import service and repository.
#[derive(Debug, Error)]
pub enum ImportError {
    /// Connected issue tracker read failed.
    #[error(transparent)]
    Tracker(#[from] import_tracker_core::model::TrackerError),
    /// The connected HubSpot portal could not be read.
    #[error(transparent)]
    Hubspot(#[from] import_hubspot_core::HubspotError),
    /// The connected Google Drive could not be read.
    #[error(transparent)]
    Drive(#[from] import_drive_core::DriveError),
    /// The source's import is still being rolled out and is not turned on
    /// for this user (see [`ImportRollout`]).
    #[error("the {} import is not turned on for this account yet", .0.label())]
    NotRolledOut(crate::models::ImportSource),
    /// Macro cannot read the source's API for this user through any
    /// connection (see [`SourceApiAccess`]): the import is not available,
    /// and connecting the app would not change that.
    #[error("importing from {} is not available", .0.label())]
    SourceUnavailable(crate::models::ImportSource),
    /// An item's copy is in Macro, but recording it in the ledger failed;
    /// the next run settles it. A Doc (its content stored) is published in
    /// place while its folder still reaches only the owner, and a file the
    /// upload finalizer made Ready is settled as it is, neither copied
    /// again. A Doc in a folder shared since, a file still Pending, or a
    /// copy whose content failed for good (`failed`, never published) is
    /// copied again as the next generation; once that copy is published the
    /// earlier one is resolved as a stale copy (a file trashed only while it
    /// still matches its recorded fingerprint, a Doc always kept).
    #[error("the copy was made but could not be recorded yet")]
    CopyNotRecorded,
    /// The connected Attio workspace could not be read.
    #[error(transparent)]
    Attio(#[from] import_attio_core::AttioError),
    /// A CRM import needs a team whose CRM the user may use.
    #[error("importing into the CRM needs a team with CRM access")]
    CrmAccessRequired,
    /// The user's team is no longer the one the reviewed plan was staged for
    /// (the team every request, lookup and resolve of the write names).
    #[error("your team changed since this import was planned; plan it again")]
    CrmTeamChanged,
    /// The CRM record an earlier write of this object made was deleted in
    /// Macro since, or the user can no longer see it; it is not made again.
    #[error(
        "an earlier import made this record, and it was deleted in Macro since or you can no longer see it, so it is not made again"
    )]
    CrmRecordUnavailable,
    /// A fenced ledger write could not take its rows within its lock or
    /// statement bound, or lost a deadlock: nothing was written, and the
    /// object can be retried.
    #[error("the import was busy with this object; plan again to retry it")]
    LedgerBusy,
    /// Another attempt holds the import's run now: a fenced write changed
    /// nothing, and the job leaves the run to that attempt.
    #[error("another process is finishing this import")]
    Superseded,
    /// AI work was refused or usage validation is temporarily unavailable.
    #[error(transparent)]
    Admission(#[from] ai_billing_core::AiAdmissionError),
    /// This source does not support user-triggered discovery.
    #[error("manual discovery is not supported for {source}", source = .0.as_ref())]
    UnsupportedDiscovery(ImportSource),
    /// Database failure.
    #[error("database error: {0}")]
    Db(rootcause::Report),
    /// Metadata failed to (de)serialize.
    #[error("invalid import metadata: {0}")]
    Metadata(#[from] serde_json::Error),
    /// An unidentified archive requires explicit administrator confirmation.
    #[error("source identity requires administrator confirmation")]
    SourceConfirmationRequired,
    /// The team is already bound to a different Slack workspace.
    #[error("source workspace does not match the team's binding")]
    SourceMismatch,
    /// Historical mappings or target shape/provenance are incompatible. No target IDs are exposed.
    #[error("conflicting import target mapping")]
    TargetConflict,
    /// Completion must follow a committed reservation for exactly this UUID.
    #[error("import target is not reserved")]
    TargetNotReserved,
    /// Notion could not be read.
    #[error(transparent)]
    Notion(#[from] import_notion_core::ports::NotionError),
    /// The user has not connected Notion, or turned it off.
    #[error("Notion is not connected")]
    NotionNotConnected,
    /// The user is on a team and has not said who should see what a Notion
    /// import writes.
    #[error("who should see the Notion import was not chosen")]
    NotionSharingRequired,
    /// The import is not in a state that allows this; the message says why.
    #[error("{0}")]
    NotReady(&'static str),
    /// The caller cannot see the Macro entity they asked to record as an import.
    #[error("you cannot access entity {0}, so it cannot be recorded as imported")]
    EntityNotAccessible(String),
    /// A running import holds the ledger row; recording now would overwrite its work.
    #[error("a running import is copying this item; wait for it to finish")]
    ImportRunning,
    /// The entity-access check itself failed, so access is unknown.
    #[error("could not check access to the entity")]
    AccessCheck(#[source] anyhow::Error),
    /// A review was presented for a plan that cannot be approved: the run
    /// failed, finished, or never started.
    #[error(transparent)]
    RunNotReviewable(#[from] UnreviewableRun),
    /// An approved write failed before anything about the plan changed (or
    /// after it was put back as it was), so approving again is safe.
    #[error("the import did not start: {0}")]
    NotStarted(Box<ImportError>),
    /// Anything else.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// Why a workspace import run cannot take a review. Only a run that is
/// planning or has a ready plan can.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UnreviewableRun {
    /// No plan was ever started for this source.
    #[error("there is no import plan to review; plan the import first")]
    Missing,
    /// Planning failed; `error_kind` says why (e.g. the grant lost access).
    /// Never carries the raw error, which can hold provider detail.
    #[error("the import plan failed; nothing can be reviewed until it is planned again")]
    Failed {
        /// Why the run failed, when it was recorded.
        error_kind: Option<RunErrorKind>,
    },
    /// The plan is already being written.
    #[error("this import is already being written; there is no plan left to review")]
    Importing,
    /// The plan was written; plan again to import more.
    #[error("this import already finished; plan it again to review a new plan")]
    Completed,
    /// The import was cancelled; plan again to review a new plan.
    #[error("this import was cancelled; plan it again to review a new plan")]
    Dismissed,
    /// The plan is still being made, so it cannot be written yet.
    #[error("this import plan is still being made; it can be approved once it is ready")]
    StillPlanning,
    /// Another review presents this plan; only that review can approve it.
    #[error("another review presents this import plan; approve that one instead")]
    PresentedElsewhere,
    /// The review's plan has no rows left to write.
    #[error("this import plan has nothing left to import")]
    NothingLeft,
}

impl UnreviewableRun {
    /// The refusal in a sentence for the agent: a failed plan says why from
    /// its kind, for `source`.
    pub fn describe(&self, source: ImportSource) -> String {
        match self {
            Self::Failed { error_kind } => format!(
                "the import plan failed ({}); nothing can be reviewed until it is planned again",
                super::models::explain_failure(*error_kind, source)
            ),
            Self::Missing
            | Self::Importing
            | Self::Completed
            | Self::Dismissed
            | Self::StillPlanning
            | Self::PresentedElsewhere
            | Self::NothingLeft => self.to_string(),
        }
    }

    /// Why a run in `status` cannot take a review, or `None` when it can.
    pub fn of(status: RunStatus, error_kind: Option<RunErrorKind>) -> Option<Self> {
        match status {
            RunStatus::Running | RunStatus::Ready => None,
            RunStatus::Failed => Some(Self::Failed { error_kind }),
            RunStatus::Importing => Some(Self::Importing),
            RunStatus::Completed => Some(Self::Completed),
            RunStatus::Dismissed => Some(Self::Dismissed),
        }
    }
}

impl ImportError {
    /// The same error, marked as one that left the plan as it was. A
    /// refusal already says that.
    pub fn not_started(self) -> Self {
        match self {
            refusal @ (Self::RunNotReviewable(_) | Self::NotStarted(_)) => refusal,
            error => Self::NotStarted(Box::new(error)),
        }
    }
}

/// Result alias for import operations.
pub type Result<T> = std::result::Result<T, ImportError>;

/// Errors reading a live Slack workspace.
#[derive(Debug, Error)]
pub enum SlackSourceError {
    /// The user has no Slack connector.
    #[error("Slack is not connected")]
    NotConnected,
    /// The connector lacks a required capability.
    #[error("Slack connector capability unavailable: {0}")]
    ToolsUnavailable(&'static str),
    /// Slack temporarily refused reads due to rate limiting.
    #[error("Slack rate limit exceeded")]
    RateLimited {
        /// Provider-supplied delay before retrying, when available.
        retry_after: Option<Duration>,
    },
    /// The connection lacks a required Slack permission scope.
    #[error("missing Slack scope: {0}")]
    MissingScope(String),
    /// Any other source failure.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// Opens live Slack workspace sessions for import discovery and membership reads.
pub trait SlackWorkspaceSource: Send + Sync + 'static {
    /// Workspace reader scoped to one discovery or one import batch.
    type Session: SlackWorkspaceSession;

    /// Open a session scoped to one discovery or one import batch.
    /// Returns [`SlackSourceError::NotConnected`] when the user has no Slack
    /// connector, or [`SlackSourceError::ToolsUnavailable`] when the connector
    /// lacks a needed capability.
    fn open(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = std::result::Result<Self::Session, SlackSourceError>> + Send;
}

/// Paginated workspace reads scoped to one discovery or one import batch.
/// Pass `None` to read the first page, then the returned continuation cursor.
pub trait SlackWorkspaceSession: Send + Sync {
    /// List conversations visible to the connected user.
    fn list_conversations(
        &self,
        cursor: Option<&str>,
    ) -> impl Future<Output = std::result::Result<SlackConversationPage, SlackSourceError>> + Send;

    /// List the members of one Slack conversation.
    fn conversation_members(
        &self,
        conversation: &SlackConversationId,
        cursor: Option<&str>,
    ) -> impl Future<Output = std::result::Result<SlackMemberPage, SlackSourceError>> + Send;

    /// List the workspace user directory.
    fn list_users(
        &self,
        cursor: Option<&str>,
    ) -> impl Future<Output = std::result::Result<SlackUserPage, SlackSourceError>> + Send;
}

/// Persistence for the import ledger and discovery runs.
///
/// Status writes are compare-and-swaps that report whether they happened, so
/// concurrent discovery jobs, import jobs, and user actions interleave without
/// clobbering each other.
pub trait ImportRepo: Send + Sync + 'static {
    /// The user's own row for `(source, foreign_id)`, regardless of status.
    fn get_own_by_foreign_id(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        foreign_id: &str,
    ) -> impl Future<Output = Result<Option<ImportEntity>>> + Send;

    /// A teammate's `imported` row for `(source, foreign_id)` shared with the
    /// user's team, if any.
    fn find_team_imported(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        foreign_id: &str,
    ) -> impl Future<Output = Result<Option<ImportEntity>>> + Send;

    /// Upsert a `staged` row. Inserts, or refreshes the metadata of an
    /// existing `staged` row. Returns `None` when the user's row exists in a
    /// non-staged status (imported / importing / discarded) — the caller
    /// decides what that means.
    fn upsert_staged(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        kind: ImportKind,
        initiator: Initiator,
        foreign_id: &str,
        metadata: &serde_json::Value,
    ) -> impl Future<Output = Result<Option<ImportEntity>>> + Send;

    /// Upsert an `imported` row (used when an agent already created the
    /// entity, e.g. from chat). Overwrites any non-imported own row; an
    /// already-imported row is left untouched (first mapping wins). Returns
    /// the row as stored.
    #[allow(clippy::too_many_arguments)]
    fn upsert_imported(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        kind: ImportKind,
        initiator: Initiator,
        foreign_id: &str,
        metadata: &serde_json::Value,
        entity_id: &str,
        entity_type: &str,
        team_id: Option<Uuid>,
    ) -> impl Future<Output = Result<ImportEntity>> + Send;

    /// The user's own row by ledger id.
    fn get(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<ImportEntity>>> + Send;

    /// Visible rows for the user: their own, plus teammates' team-imported
    /// rows (deduplicated against the user's own rows by `(source,
    /// foreign_id)`, own row winning). Newest first.
    fn list(
        &self,
        user: &MacroUserIdStr<'static>,
        source: Option<ImportSource>,
        status: Option<ImportStatus>,
    ) -> impl Future<Output = Result<Vec<ImportEntity>>> + Send;

    /// CAS the user's own `staged` rows in `ids` to `importing`. Returns the
    /// rows that flipped (missing / non-staged ids are skipped, not errors).
    fn mark_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<ImportEntity>>> + Send;

    /// CAS one `importing` row to `imported` with the entity it became,
    /// recording `team_id` when given (a row's team claim is kept
    /// otherwise). Rows waiting on it ([`NotionPlanRepo::wait_on`]) link to
    /// the same entity.
    fn mark_imported(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        entity_id: &str,
        entity_type: &str,
        team_id: Option<Uuid>,
    ) -> impl Future<Output = Result<Option<ImportEntity>>> + Send;

    /// CAS one `importing` row back to `staged`, recording the failure and
    /// dropping its team claim. Rows waiting on it go back to `staged` too.
    fn mark_import_failed(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        error: &str,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Bump `updated_at` on the user's still-`importing` rows in `ids` — the
    /// running batch's heartbeat, proving a live process still owns them.
    fn touch_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<u64>> + Send;

    /// CAS the user's `importing` rows whose heartbeat stopped more than
    /// `older_than_secs` ago back to `staged`. Import jobs are in-process
    /// tasks: a crash or restart mid-job orphans its rows, and nothing else
    /// can move them again. Notion workspace plan rows are left to the
    /// adopting process ([`NotionRunRepo`]). Returns how many were reaped.
    fn fail_stale_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        older_than_secs: i64,
    ) -> impl Future<Output = Result<u64>> + Send;

    /// CAS one of the user's own `staged` rows to `discarded`. Returns
    /// whether it happened.
    fn discard(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// The user's team, when they are on one.
    fn user_team_id(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<Uuid>>> + Send;

    /// IDs of the team's members. Macro user IDs encode emails, so this is
    /// the roster the import domain matches Slack emails against.
    fn team_members(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>>> + Send;

    /// All discovery runs for the user.
    fn list_runs(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<ImportRun>>> + Send;

    /// CAS a discovery run to `running`. Wins when no run exists or the
    /// existing status is in `from`. Returns whether this call won.
    fn start_run(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        from: &[RunStatus],
    ) -> impl Future<Output = Result<bool>> + Send;

    /// CAS the user's runs stuck in `running` (or the legacy `importing`) for
    /// more than `older_than_secs` to `failed`. Discovery is an in-process
    /// task: a crash or deploy mid-run leaves the row behind, and the UI
    /// cannot start a new run while one looks active. Notion runs are adopted
    /// instead ([`NotionRunRepo`]). Returns how many were reaped.
    fn fail_stale_runs(
        &self,
        user: &MacroUserIdStr<'static>,
        older_than_secs: i64,
    ) -> impl Future<Output = Result<u64>> + Send;

    /// CAS the `running` run for `source` to `to` (ready/failed), recording
    /// `error` when there is one. Returns whether it happened.
    fn finish_run(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        to: RunStatus,
        error: Option<&str>,
    ) -> impl Future<Output = Result<bool>> + Send;
}

/// Narrow canonical Slack ledger persistence shared by archive and onboarding.
///
/// Callers authorize the explicit team before invoking this port. Target access,
/// exact DM membership, and administrator authorization remain domain-service
/// responsibilities: a reservation is provenance, not an access grant.
/// Each operation commits and releases its connection before returning.
pub trait CanonicalImportRepo: Send + Sync + 'static {
    /// Read the durable binding; `None` means the team is not yet bound.
    fn source_binding(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Option<ImportSourceBinding>>> + Send;

    /// Bind once, reject known mismatches, and retain the first unknown-source
    /// confirmation timestamp. Every unidentified archive requires confirmation,
    /// even when a known binding exists. A later known identity may resolve a
    /// previously confirmed-unknown binding but never replace a known identity.
    fn bind_source(
        &self,
        team_id: Uuid,
        workspace_id: Option<&SlackWorkspaceId>,
        confirmed_unknown: bool,
    ) -> impl Future<Output = Result<ImportSourceBinding>> + Send;

    /// Reserve one stable UUID, considering BOTH own imported rows (even after a
    /// team change) and rows explicitly shared with this team. Reject ambiguous,
    /// cross-team, non-channel or incompatible mappings rather than choosing one.
    /// `existing_channel_id` is an optional already-authorized target to claim
    /// (e.g. an exact-pair DM); it must agree with every historical mapping and
    /// cannot replace a committed pending UUID. Without it, allocate UUIDv7.
    /// Private/DM historical targets require either this explicit authorization
    /// or an earlier ready reservation in this namespace.
    fn reserve_target(
        &self,
        user: &MacroUserIdStr<'static>,
        key: &ImportTargetKey,
        kind: ImportTargetKind,
        existing_channel_id: Option<Uuid>,
    ) -> impl Future<Output = Result<ImportTargetReservation>> + Send;

    /// Complete exactly the reserved UUID after idempotent channel creation.
    /// Revalidate target type/team and preserve the first mapping. Private/DM
    /// provenance is stored ONLY in the reservation, never a team-visible ledger
    /// row. Team ledger rows may be published separately through `ImportRepo`.
    fn complete_target(
        &self,
        key: &ImportTargetKey,
        channel_id: Uuid,
        kind: ImportTargetKind,
    ) -> impl Future<Output = Result<ImportTargetReservation>> + Send;
}

/// Side-effect-free canonical reads, separate from reservation and legacy listings.
pub trait ImportTargetReader: Send + Sync + 'static {
    /// Exact IDs in an explicit bound namespace. At most 500 IDs per call; returns
    /// one outcome per input, in order. Unknown-source confirmation is not domain
    /// evidence. Never creates reservations, locks rows, or grants read access.
    fn lookup_targets(
        &self,
        team: Uuid,
        binding: &ImportSourceBinding,
        channels: &[super::models::SlackConversationId],
    ) -> impl Future<Output = Result<Vec<super::models::ImportTargetLookup>>> + Send;
}

/// System properties to set on an imported task, already normalized to
/// Macro's vocabulary by the import service (the creator applies them
/// best-effort — a property that fails to apply never fails the import).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedTaskProperties {
    /// Macro status display label (`Not Started` … `Canceled`).
    pub status: Option<String>,
    /// Macro priority display label (`Low` … `Urgent`).
    pub priority: Option<String>,
    /// Due date as an ISO date (`YYYY-MM-DD`).
    pub due_date: Option<String>,
    /// Assignee email, resolved against the user's team roster.
    pub assignee_email: Option<String>,
}

/// When a source page was created and last edited, so its copy sorts by
/// when it was written there rather than by when it was copied in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceDates {
    /// When the page was created.
    pub created: chrono::DateTime<chrono::Utc>,
    /// When the page was last edited.
    pub last_edited: chrono::DateTime<chrono::Utc>,
}

impl From<&NotionPage> for SourceDates {
    fn from(page: &NotionPage) -> Self {
        Self {
            created: page.created,
            last_edited: page.last_edited,
        }
    }
}

/// Properties recovered from a Notion page and attached to the imported
/// Macro document. The creator applies these best-effort after the document
/// exists, so unsupported or invalid values never prevent the body import.
#[derive(
    Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub struct ImportedDocumentProperties {
    /// Ordinary Notion database properties.
    #[serde(default)]
    pub values: Vec<ImportedDocumentProperty>,
    /// Notion tag/label values, mapped onto Macro's personal tag set.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// One named property recovered from a Notion database page.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportedDocumentProperty {
    /// Property display name.
    pub name: String,
    /// Typed property value.
    pub value: ImportedDocumentPropertyValue,
}

/// Portable property values that have direct Macro property equivalents.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum ImportedDocumentPropertyValue {
    /// Boolean value.
    Boolean {
        /// Imported value.
        value: bool,
    },
    /// Date or date-time value, encoded as ISO-8601.
    Date {
        /// Imported value.
        value: String,
    },
    /// Numeric value.
    Number {
        /// Imported value.
        value: f64,
    },
    /// Plain text value.
    String {
        /// Imported value.
        value: String,
    },
    /// One or more select labels.
    Select {
        /// Imported option labels.
        values: Vec<String>,
        /// Whether the source property accepts multiple options.
        multi: bool,
    },
    /// One or more URLs.
    Link {
        /// Imported URLs.
        urls: Vec<String>,
        /// Whether the source property accepts multiple links.
        multi: bool,
    },
}

/// What a Notion page's references point to in Macro, so the page converts
/// with live mentions instead of links back to Notion.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NotionLinks {
    /// Page-local database placements, counted per container.
    pub databases: Vec<NotionDatabaseOccurrence>,
    /// Notion page → the Macro document it becomes.
    pub pages: HashMap<NotionId, NotionPageLink>,
    /// Notion person → the Macro user they are.
    pub users: HashMap<NotionId, NotionUserLink>,
}

/// A reference parsed from an imported body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NotionLinkReference {
    /// Exact Notion page or database container.
    pub id: NotionId,
    /// The selected view, when one was specified.
    pub view_id: Option<NotionId>,
}

/// A currently available, confirmed import destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotionLinkDestination {
    /// Imported page identity.
    Page(Uuid),
    /// Imported database, starter table and optional saved view.
    Database {
        /// Database identity.
        database: Uuid,
        /// Recorded table identity.
        table: databases_types::TableId,
        /// Selected existing view.
        view: Option<databases_types::views::ViewId>,
    },
}

/// A Notion body read at its import-produced revision.
pub struct ImportedLinkBody {
    /// The collaborative state used to prepare a delta.
    pub snapshot: Vec<u8>,
    /// The expected version vector for compare-and-set.
    pub revision: Vec<u8>,
    /// Exact references represented by owned hyperlink nodes.
    pub references: Vec<NotionLinkReference>,
}

/// Output of a workspace body write, including an optional deferred-link receipt.
pub struct CreatedImportDocument {
    /// Destination document identifier.
    pub id: String,
    /// Fingerprint of the initial body revision, minted only on creation.
    pub link_revision: Option<Uuid>,
}

/// A resolved or unavailable database placement in one body.
#[derive(Debug, Clone, PartialEq)]
pub struct NotionDatabaseOccurrence {
    /// Container id from the URL pathname.
    pub container_id: NotionId,
    /// Zero-based ordinal for that container in this body.
    pub ordinal: usize,
    /// The destination or explicit fallback.
    pub target: NotionDatabaseTarget,
}

/// Database cards require an existing destination and a translated selected view.
#[derive(Debug, Clone, PartialEq)]
pub enum NotionDatabaseTarget {
    /// An editable database card.
    Resolved {
        /// Destination database.
        database_id: Uuid,
        /// Destination table.
        table_id: databases_types::TableId,
        /// Translated saved view, when available.
        view_id: Option<databases_types::views::ViewId>,
    },
    /// A named source link with a typed reason.
    Fallback(NotionDatabaseFallback),
}

/// Why a placement cannot become a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotionDatabaseFallback {
    /// Connection lacks permission.
    NoAccess,
    /// Source or container does not exist.
    NotFound,
    /// Review excluded the source or selected another representation.
    NotImported,
    /// Identity or selected view cannot be resolved.
    Unresolved,
}

/// The Macro document a Notion page becomes.
#[derive(Debug, Clone, PartialEq)]
pub struct NotionPageLink {
    /// The document id, minted before the document exists.
    pub document_id: Uuid,
    /// Its name.
    pub name: String,
}

/// The Macro user a Notion person is.
#[derive(Debug, Clone, PartialEq)]
pub struct NotionUserLink {
    /// The Macro user id.
    pub user_id: MacroUserIdStr<'static>,
    /// Their email, lowercase.
    pub email: String,
}

/// Creates the Macro entities imports become, and checks the caller can see
/// an existing one before it is recorded as an import. Implemented by the
/// host service against its real document/channel and entity-access
/// services; the fixed
/// source → entity-type mapping is enforced by the import service, which
/// only ever calls the creator matching the row's source.
pub trait EntityCreator: Send + Sync + 'static {
    /// Whether `user` can view `entity_id`, an entity of `source`'s fixed
    /// type, before it is recorded as that source's import. Recording an
    /// entity grants nothing, so an entity the user cannot see is refused.
    fn can_view(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        entity_id: &str,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Create a task document, applying `properties` best-effort once the
    /// task exists. Returns the new entity id.
    fn create_task(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        markdown: &str,
        properties: &ImportedTaskProperties,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Create a document from a Notion page in Notion's enhanced markdown,
    /// its references resolved through `links`. Returns the new entity id.
    fn create_notion_document(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        notion_markdown: &str,
        links: &NotionLinks,
        properties: &ImportedDocumentProperties,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Ensure the reserved Slack Team channel, using its canonical UUID and
    /// normalized source identity. Reuse must preserve existing settings and
    /// memberships and must not replay first-creation effects. Participant emails
    /// are matched against the team roster best-effort on initial creation only.
    /// Returns the persisted channel ID, never a discarded creation candidate.
    fn create_channel(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        target: &ImportTargetReservation,
        participant_emails: &[String],
    ) -> impl Future<Output = anyhow::Result<Uuid>> + Send;
}

/// A database a workspace import just created, with the starter table and its
/// title column, which the import reuses for the first data source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDatabase {
    /// The new database.
    pub database_id: Uuid,
    /// The table every new database starts with.
    pub table: databases_types::TableId,
    /// That table's title column.
    pub title_column: databases_types::ColumnId,
}

/// The source holder's durable table identity and fidelity report.
#[derive(Debug, Clone)]
pub struct RecordedDatabaseMapping {
    /// The exact imported table, regardless of its current UI tab position.
    pub table: databases_types::TableId,
    /// Exact saved view receipt, if a Notion view was requested.
    pub view: Option<databases_types::views::ViewId>,
    /// Losses from the copy being reused.
    pub warnings: Vec<crate::models::FidelityWarning>,
}

/// An accessible destination, including the saved views that actually exist.
#[derive(Debug, Clone)]
pub struct ImportedDatabase {
    /// Starter table identity.
    pub database_id: Uuid,
    /// The exact table recorded by the source's holder.
    pub table: databases_types::TableId,
    /// Existing views of that table.
    pub views: Vec<databases_types::views::ViewId>,
}

/// Something a workspace import shares with the user's team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedEntity {
    /// A folder, and everything in it.
    Folder(Uuid),
    /// A document.
    Document(Uuid),
    /// A database, with its rows.
    Database(Uuid),
}

/// A team member a Notion person can be matched to, by email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamMember {
    /// The member's Macro user id.
    pub user_id: MacroUserIdStr<'static>,
    /// Their email, lowercase.
    pub email: String,
}

/// Approved visibility of an entity written by a reviewed workspace import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportVisibility {
    /// Disable link sharing and omit explicit team grants.
    Personal,
    /// Retain entity/team link defaults and allow explicit team sharing.
    Shared,
}

impl ImportVisibility {
    /// Convert the reviewed sharing decision into the writer's visibility contract.
    pub fn from_shared(shared: bool) -> Self {
        match shared {
            true => Self::Shared,
            false => Self::Personal,
        }
    }
}

pub use super::models::{TaskImportNotice, TaskImportNoticeCount, TaskImportNoticeReason};

/// The task created by the writer and any permission-preserving omission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedImportTask {
    /// The created or resumed document's id.
    pub id: String,
    /// A notice the import must persist before recording the task as complete.
    pub notice: Option<TaskImportNoticeReason>,
}

/// Why a new structural folder is separate from an existing branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FolderSeparation {
    /// Keep Personal contents apart from a Shared branch.
    #[serde(rename = "shared_branch")]
    PersonalFromShared,
    /// Avoid granting access to earlier Personal contents.
    #[serde(rename = "personal_contents")]
    SharedFromPersonal,
    /// Preserve the user's removal of a Shared branch's team grant.
    #[serde(rename = "sharing_removed")]
    SharedAfterGrantRemoval,
}

impl ImportVisibility {
    /// Assignment grants are allowed only by a Shared verdict or to the owner.
    pub fn task_assignee_notice(
        self,
        owner: &MacroUserIdStr<'_>,
        assignee: &MacroUserIdStr<'_>,
    ) -> Option<TaskImportNoticeReason> {
        match self {
            Self::Personal if owner != assignee => {
                Some(TaskImportNoticeReason::PersonalAssigneeOmitted)
            }
            _ => None,
        }
    }
}

/// One job's hold on a run's lease: the worker that took it, the run's
/// adoption count when it did, and the review a write job writes. Every
/// adoption bumps the count, so a job whose run was adopted again, even by
/// its own process, no longer matches and is fenced out; a write job whose
/// review was cancelled and replaced (the count starts again) no longer
/// matches the new review's run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunLease {
    /// The worker holding the run's lease.
    pub owner: Uuid,
    /// `import_run.adoptions` as this job took the lease.
    pub epoch: i16,
    /// `import_run.review_id` a write job writes. A planning job has none:
    /// its run is presented (given a review) while it plans.
    pub review: Option<Uuid>,
    /// `import_run.attempt_id` as this job took the lease: new on every
    /// take, adoption and admitted retry, so it tells apart two jobs whose
    /// owner, adoption count and review match (a retry by the same process
    /// after the count was reset). Drive's copies are fenced on it.
    pub attempt: Uuid,
}

/// What a write holds over one ledger row: the run's lease as the write
/// took it and, for a team object, the team claim. A teammate taking the
/// claim over, or the run's lease lapsing or being adopted again, fences
/// that write out of the row's ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldClaim {
    /// The team whose claim the row must still hold; `None` for a row that
    /// links a teammate's copy and holds no claim.
    pub team: Option<Uuid>,
    /// The write's lease on its run.
    pub lease: RunLease,
}

/// A row a held (CRM) finish imported, and the users whose rows were waiting
/// on it and went back to staged, so their reviews can be told.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldFinish {
    /// The finished row.
    pub row: ImportEntity,
    /// The users whose waiting rows were released.
    pub released: Vec<String>,
}

/// How a fenced ledger write ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldWrite<T> {
    /// Written.
    Done(T),
    /// The row left `importing` or lost its team claim: not this write's.
    Skipped,
    /// The write's lease no longer holds the run: its job must stop and
    /// leave the run to the job holding it.
    LeaseLost,
}

/// The physical app entity recorded by an import generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportedTarget {
    /// A folder outside trash.
    Folder(Uuid),
    /// A document or task outside trash.
    Document(Uuid),
    /// A database app entity outside trash.
    Database(Uuid),
    /// A tracker project; initiatives support permanent deletion.
    Initiative(Uuid),
}

impl ImportedTarget {
    /// Interpret a recognized ledger entity type and validated UUID.
    pub fn from_entity(id: &str, kind: &str) -> Option<Self> {
        let id = id.parse().ok()?;
        match kind {
            // `document`: a file document (a PDF, an image, a deck).
            "md" | "task" | "document" => Some(Self::Document(id)),
            "project" => Some(Self::Folder(id)),
            "database" => Some(Self::Database(id)),
            "initiative" => Some(Self::Initiative(id)),
            _ => None,
        }
    }
}

/// Reads lifecycle state through the imported entity's owning domain.
pub trait ImportedTargetReader: Send + Sync + 'static {
    /// Whether an imported target exists outside trash, independently of
    /// viewer permissions. Transient read failures must be returned.
    fn target_exists(
        &self,
        target: ImportedTarget,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;
}

/// Creates workspace folders, documents, tasks and databases through their
/// owning services, with the same permissions, search and sync as ordinary writes.
pub trait WorkspaceWriter: ImportedTargetReader {
    /// Idempotently create a Macro project (initiative) with the ledger's
    /// stable id and the approved visibility, using attributed creation.
    fn create_tracker_project(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        visibility: ImportVisibility,
    ) -> impl Future<Output = anyhow::Result<Uuid>> + Send;

    /// Idempotently create a task from ordinary markdown, applying normalized
    /// task properties and approved visibility. Explicit team grants are deferred
    /// until relationship enrichment succeeds. Persist any returned omission notice.
    /// Created and updated with the source's `dates` where it has them, so an
    /// import of old work stays out of Home. Never uses Notion conversion.
    #[expect(
        clippy::too_many_arguments,
        reason = "a task carries its id, content, properties, dates and visibility"
    )]
    fn create_tracker_task(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        properties: &ImportedTaskProperties,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> impl Future<Output = anyhow::Result<CreatedImportTask>> + Send;

    /// Apply project, parent/subtask relationships and labels after all tasks
    /// exist. Safe to repeat; never points at a failed or excluded row.
    fn link_tracker_task(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        relations: &TrackerTaskRelations,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Create a folder, inside `parent` when given, dated by what is written
    /// into it rather than by when it was made. Returns the folder id.
    fn create_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        parent: Option<Uuid>,
        visibility: ImportVisibility,
    ) -> impl Future<Output = anyhow::Result<Uuid>> + Send;

    /// Whether `folder` or an ancestor has an explicit grant beyond its owner.
    /// Link permissions alone do not grant access to descendants.
    fn folder_has_explicit_grant(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Whether the owner's current team already has a direct explicit Edit grant.
    fn folder_has_team_edit_grant(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Whether `folder` still exists and `user` can create inside it.
    fn folder_exists(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Create document `id` from a Notion page (Notion's enhanced markdown,
    /// references resolved through `links`) inside `folder` when given,
    /// applying `properties` best-effort and keeping the page's `dates` when
    /// known. Returns the document id. Safe to repeat: when document `id`
    /// exists already (an interrupted earlier attempt), it is left as it is
    /// and its id returned.
    #[allow(clippy::too_many_arguments)]
    fn create_document(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        notion_markdown: &str,
        links: &NotionLinks,
        properties: &ImportedDocumentProperties,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> impl Future<Output = anyhow::Result<CreatedImportDocument>> + Send;

    /// Verify the actual owner of a personal link destination. An owned
    /// ledger row can point at a teammate's copy the user adopted earlier.
    fn owns_notion_link_target(
        &self,
        user: &MacroUserIdStr<'static>,
        target: ImportedTarget,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Read link candidates only if the owner and the import-produced revision still match.
    fn inspect_import_links(
        &self,
        user: &MacroUserIdStr<'static>,
        document: Uuid,
        receipt: Uuid,
    ) -> impl Future<Output = anyhow::Result<Option<ImportedLinkBody>>> + Send;

    /// Apply only the resolved hyperlink replacements at the inspected revision.
    fn rewrite_import_links(
        &self,
        user: &MacroUserIdStr<'static>,
        document: Uuid,
        body: ImportedLinkBody,
        links: &[(NotionLinkReference, NotionLinkDestination)],
    ) -> impl Future<Output = anyhow::Result<usize>> + Send;

    /// Reapply a marked task's assignee under its current reviewed visibility.
    /// Preserve its content and other properties; return property-write failures.
    fn reapply_task_assignee(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        email: &str,
        visibility: ImportVisibility,
    ) -> impl Future<Output = anyhow::Result<Option<TaskImportNoticeReason>>> + Send;

    /// Create task `id` from a Notion page (as for [`Self::create_document`],
    /// and as safe to repeat) inside `folder` when given, applying
    /// `properties` best-effort and keeping the page's `dates`. Returns the
    /// task and any omission notice, which the caller must persist.
    #[expect(
        clippy::too_many_arguments,
        reason = "a task carries its id, content, links, properties, folder and dates"
    )]
    fn create_task(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        notion_markdown: &str,
        links: &NotionLinks,
        properties: &ImportedTaskProperties,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> impl Future<Output = anyhow::Result<CreatedImportTask>> + Send;

    /// Check current view access before reading another holder's table marker.
    fn database_access(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;

    /// Verify the recorded table belongs to an accessible database and read its views.
    fn database(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        table: databases_types::TableId,
    ) -> impl Future<Output = anyhow::Result<ImportedDatabase>> + Send;

    /// Create a deterministic saved view once, reusing it after a lost marker.
    fn ensure_database_view(
        &self,
        user: &MacroUserIdStr<'static>,
        database: Uuid,
        table: databases_types::TableId,
        id: databases_types::views::ViewId,
        view: databases_types::views::NewView,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Create owner-only database `id` atomically in the reviewed folder.
    fn create_database(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        folder: Option<Uuid>,
    ) -> impl Future<Output = anyhow::Result<NewDatabase>> + Send;

    /// Apply `ops` to a database `user` created, in one transaction. Ops may
    /// refer to ids minted earlier in the same batch.
    fn apply_database_ops(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
        ops: Vec<databases_types::DatabaseOp>,
    ) -> impl Future<Output = anyhow::Result<Vec<databases_types::OpResult>>> + Send;

    /// Share `entity`, which `user` owns, with `user`'s team at edit level.
    /// Sharing a folder reaches everything inside it, folders included.
    /// Safe to repeat.
    fn share_with_team(
        &self,
        user: &MacroUserIdStr<'static>,
        entity: SharedEntity,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// The members of `user`'s team (including `user`), for matching Notion
    /// people by email. Empty when the user has no team.
    fn team_members(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = anyhow::Result<Vec<TeamMember>>> + Send;
}

/// Stable task/project relationships resolved from a reviewed tracker plan.
#[derive(Debug, Clone, Default)]
pub struct TrackerTaskRelations {
    /// Macro project (initiative) containing this task.
    pub project: Option<Uuid>,
    /// Macro parent task, if it was imported successfully.
    pub parent: Option<Uuid>,
    /// Source labels, mapped to personal tags.
    pub labels: Vec<String>,
}

/// One object of a workspace import plan, ready to stage.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanRow {
    /// What the object is.
    pub kind: ImportKind,
    /// The object's id in the source.
    pub foreign_id: String,
    /// The `foreign_id` of the plan row it sits under, if any.
    pub parent_foreign_id: Option<String>,
    /// The row's metadata, already capped.
    pub metadata: serde_json::Value,
}

/// What an owner's approval of a reviewed plan decides, row by row.
#[derive(Debug, Default)]
pub struct ReviewedApproval {
    /// Rows the owner chose to share with the team.
    pub shared: Vec<Uuid>,
    /// Rows the owner chose to keep personal.
    pub personal: Vec<Uuid>,
    /// Rows left out: excluded by the owner or planned as skip.
    pub discard: Vec<Uuid>,
    /// Rows to write.
    pub claim: Vec<Uuid>,
}

/// Ledger operations a workspace import needs beyond single-row staging.
pub trait NotionPlanRepo: Send + Sync + 'static {
    /// Stop a writing object whose reviewed link no longer determines its
    /// shape. Leave it staged for a fresh plan, releasing its claim/waiters.
    fn require_replan(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        reason: &str,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Before writing a replacement, remove a reviewed link's obsolete target
    /// without changing its reviewed verdict. CAS on the writing row.
    fn clear_stale_link(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Replace a finished, deleted target's ledger generation after the domain
    /// checked its liveness. CAS on the row and target id; never reset an
    /// importing row. Preserve children; clear old written markers, claims
    /// and obsolete reviewed link pointers.
    /// The caller must own the row or belong to the holder's team. Recheck
    /// physical deletion through `still_deleted` after locking that generation.
    /// A restored target or transient read error preserves it. `reason` reports
    /// a deleted finished object skipped while the rest of a write continues.
    /// With `fence` (a Drive plan's attempt), the run row is locked first and
    /// the renewal refused with [`ImportError::Superseded`] once another
    /// attempt holds the run.
    fn renew_deleted_copy<F, Fut>(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        entity_id: &str,
        reason: Option<&str>,
        fence: Option<RunAttempt>,
        still_deleted: F,
    ) -> impl Future<Output = Result<bool>> + Send
    where
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = Result<bool>> + Send;

    /// Replace `user`'s current plan for `source`: drop the staged rows of the
    /// previous plan, then stage `rows` in order (parents before children),
    /// linking each to its parent row and to the review the `running` run
    /// records, if one presents it already. Objects already importing or
    /// imported keep their rows. Returns the rows now staged.
    fn replace_plan(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        rows: &[PlanRow],
    ) -> impl Future<Output = Result<Vec<ImportEntity>>> + Send;

    /// Rewrite the metadata of the user's staged plan rows for `rows`'
    /// objects (by `foreign_id`), as the decision model answers for them.
    /// Rows no longer staged are left alone. Returns how many changed.
    fn update_plan_rows(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        rows: &[PlanRow],
    ) -> impl Future<Output = Result<u64>> + Send;

    /// External dependency ids in this owner's exact staged Notion review.
    fn dependency_ids(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
    ) -> impl Future<Output = Result<Vec<Uuid>>> + Send;

    /// Teammates' rows for the Notion objects `foreign_ids` that hold the
    /// user's team's claim (`importing` or `imported`, shared with the team).
    fn team_copies(
        &self,
        user: &MacroUserIdStr<'static>,
        foreign_ids: &[String],
    ) -> impl Future<Output = Result<Vec<ImportEntity>>> + Send;

    /// Record the sharing the user chose on their staged plan rows: `shared`
    /// become shared with the team, `personal` not. Returns how many changed.
    fn set_plan_sharing(
        &self,
        user: &MacroUserIdStr<'static>,
        shared: &[Uuid],
        personal: &[Uuid],
    ) -> impl Future<Output = Result<u64>> + Send;

    /// CAS the user's own `staged` rows in `ids` to `importing`, claiming
    /// each of `shared` for `team_id` unless a teammate holds the team's
    /// claim on the same object. The team's partial unique index makes the
    /// claim exclusive, so two teammates writing the same object at once
    /// cannot both hold it. Returns the rows that moved, with the claims
    /// taken.
    fn claim_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        ids: &[Uuid],
        shared: &[Uuid],
        team_id: Option<Uuid>,
    ) -> impl Future<Output = Result<Vec<ImportEntity>>> + Send;

    /// [`Self::claim_importing`] for an approved write of `review_id`, in
    /// one transaction that first share-locks the user's `source` run and
    /// finds it still writing that review. A run a cancel (or anything else)
    /// moved meanwhile claims nothing and returns `None`, and the cancel,
    /// which locks the run before the rows, sees either no claim or every
    /// claimed row. The run's `review_id` is set when the write takes its
    /// lease (`hold_new_run`), so this is called after that. Bounded like a
    /// fenced write: [`ImportError::LedgerBusy`] when the rows stay locked.
    fn claim_reviewed(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
        ids: &[Uuid],
        shared: &[Uuid],
        team_id: Option<Uuid>,
    ) -> impl Future<Output = Result<Option<Vec<ImportEntity>>>> + Send;

    /// Who writes the object of the user's `importing` row `import_id` for
    /// `team_id`. With `claim` set the row takes the claim when nobody holds
    /// it, or when its holder's import stopped (no live lease on a writing
    /// run); otherwise it writes a copy of its own. Bounded like a fenced
    /// write: [`ImportError::LedgerBusy`] when the rows stay locked.
    fn claim_team_object(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        team_id: Uuid,
        claim: bool,
    ) -> impl Future<Output = Result<TeamClaim>> + Send;

    /// [`WrittenObjects::record_written`] for one object of a row whose team
    /// claim `held` names: recorded only while the row is still `importing`,
    /// still holds that claim, and the writer's run still holds a live lease
    /// for `held.worker`, all in one statement. Returns whether the claim
    /// held; a writer whose claim was taken over, or whose lease lapsed,
    /// records nothing.
    fn record_held_written(
        &self,
        user: &MacroUserIdStr<'static>,
        object: &WrittenObject,
        held: HeldClaim,
    ) -> impl Future<Output = Result<HeldWrite<()>>> + Send;

    /// [`ImportRepo::mark_imported`] for a row `held` names, fenced as
    /// [`Self::record_held_written`] is: the team claim is kept, never
    /// restored. Unlike `mark_imported`, the rows waiting on it are not
    /// linked to it: they go back to `staged` with
    /// [`crate::models::TEAMMATE_IMPORTED`], so each is planned again
    /// and links the copy as its own user.
    fn mark_held_imported(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        entity_id: &str,
        entity_type: &str,
        held: HeldClaim,
    ) -> impl Future<Output = Result<HeldWrite<HeldFinish>>> + Send;

    /// [`ImportRepo::mark_import_failed`] fenced on `lease`, as
    /// [`Self::record_held_written`] is.
    fn fail_held(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        error: &str,
        lease: RunLease,
    ) -> impl Future<Output = Result<HeldWrite<()>>> + Send;

    /// Make the user's `importing` row `import_id` wait on the teammate's row
    /// `holder`, which links it once `holder` is imported. Returns `false`
    /// (and changes nothing) when `holder` is no longer being written.
    fn wait_on(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        holder: Uuid,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Tie the current plan to `review_id`, presented in `session_id`: its
    /// staged rows, and the run while it is still planning (`running`), so
    /// rows staged later are tied too. The first review presenting a plan
    /// keeps its session, which hears when the plan is ready and when its
    /// write ends. A ready run takes the review too when it has none yet.
    /// Returns how many rows it tied, or [`ImportError::RunNotReviewable`]
    /// when the run is not planning or ready (failed, finished, or missing)
    /// or another review already holds it, changing nothing.
    fn attach_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
        session_id: AgentSessionId,
    ) -> impl Future<Output = Result<u64>> + Send;

    /// Release `review_id`'s hold on the plan (`import_run.review_id`) and
    /// untie the staged rows it holds, so the next review can present the
    /// plan. Rows already being written and finished runs keep it.
    fn release_review(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Start writing the plan `review_id` presents: move the run from
    /// `ready` to `importing` in one statement, only while that review holds
    /// it (`import_run.review_id`, or, for a plan presented before the run
    /// recorded its review, staged rows tied to it). Otherwise change nothing
    /// and refuse with [`ImportError::RunNotReviewable`]: still planning,
    /// another review's plan, or a failed, finished, cancelled or missing run
    /// (except below). The first start records the review it admitted
    /// (`import_run.write_review_id`, cleared by a new plan); a write that
    /// then failed may be started again by that review alone, once no
    /// earlier writer's lease is live, with its adoptions reset. Returns the
    /// status the write started from (`ready` or `failed`).
    fn start_reviewed_write(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
    ) -> impl Future<Output = Result<RunStatus>> + Send;

    /// Approve the plan `review_id` presents in one transaction: the same
    /// fence as [`Self::start_reviewed_write`], the owner's sharing choices,
    /// the rows it leaves out (`discard`) and the rows it writes (`claim`,
    /// moved to `importing`), all scoped to that review's staged rows. A
    /// process that stops at any point leaves either the plan untouched or
    /// the whole approval recorded, so an adopted write resumes from exactly
    /// the claimed rows. Refuses like `start_reviewed_write`; returns the
    /// status the write started from.
    fn approve_reviewed_write(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        review_id: Uuid,
        approval: &ReviewedApproval,
    ) -> impl Future<Output = Result<RunStatus>> + Send;

    /// Move `user`'s run for `source` to `to` when it is in one of `from`,
    /// dropping any lease on it. Returns whether the run moved.
    fn transition_run(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        from: &[RunStatus],
        to: RunStatus,
        error: Option<&str>,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Record what `user`'s `running` run for `source` has found so far,
    /// with `fence` only while that attempt still holds it. Returns whether
    /// the run was still running (and held).
    fn record_scan(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        scanned: ScanCounts,
        fence: Option<RunAttempt>,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Keep what the source's inventory warned about on `user`'s `running`
    /// run for `source`, replacing what an earlier plan kept. Returns whether
    /// the run was still running.
    fn set_plan_warnings(
        &self,
        user: &MacroUserIdStr<'static>,
        source: ImportSource,
        warnings: &[String],
    ) -> impl Future<Output = Result<bool>> + Send;
}

/// Who holds the user's Notion run, so an import outlives the process running
/// it.
///
/// The process planning or writing holds a lease on the run and renews it
/// while it works. Once a lease lapses (a crash or a deploy) any process may
/// adopt the run and resume the job recorded on it.
pub trait NotionRunRepo: Send + Sync + 'static {
    /// Scope leases, team claims and root folders to one workspace source.
    fn for_source(&self, source: ImportSource) -> Self
    where
        Self: Sized;

    /// Take the user's Notion run for `owner` until `lease` from now and
    /// record `job` on it. Only a run that just started (`running` or
    /// `importing`, held by nobody) can be taken. Returns the lease it
    /// took, if it did, with the attempt it starts (`import_run.attempt_id`,
    /// new on every take, adoption and admitted retry).
    fn take_run(
        &self,
        user: &MacroUserIdStr<'static>,
        owner: Uuid,
        lease: Duration,
        job: &NotionJob,
    ) -> impl Future<Output = Result<Option<RunLease>>> + Send;

    /// Extend `held` on the user's Notion run to `lease` from now. Returns
    /// `false` once the run stopped, or another job (another process, or
    /// this one after adopting the run again) holds it.
    fn renew_lease(
        &self,
        user: &MacroUserIdStr<'static>,
        held: RunLease,
        lease: Duration,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Give up `held`, so another process adopts the run at once. Returns
    /// whether it was still held.
    fn release_lease(
        &self,
        user: &MacroUserIdStr<'static>,
        held: RunLease,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Adopt up to `limit` Notion runs (only `user`'s, when given) still
    /// planning or writing whose lease lapsed, or which nobody leased and
    /// nobody touched for `stale_after` (runs started by code that predates
    /// leases). Each is held for `owner` until `lease` from now. Runs another
    /// process is adopting at the same moment are skipped.
    fn adopt_stalled_runs(
        &self,
        user: Option<&MacroUserIdStr<'static>>,
        owner: Uuid,
        lease: Duration,
        stale_after: Duration,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<AdoptedRun>>> + Send;

    /// Move the user's Notion run to `to` with `error` and its `error_kind`
    /// when it is in one of `from`, dropping any lease on it; a run cancelled meanwhile stays
    /// `dismissed` with its own error. In the same transaction, produce the
    /// system event `event` makes of the moved run, so the session presenting
    /// its review hears of the change exactly when it happens. With `held`,
    /// only a run that lease still holds moves, and one not `dismissed` only
    /// while it is still `held`'s attempt (`import_run.attempt_id`), so a
    /// writer another attempt superseded leaves the run alone. Returns the
    /// moved run, or `None` when it was in none of `from` or `held` no longer
    /// holds it.
    #[expect(
        clippy::too_many_arguments,
        reason = "the transition's fields and its fence"
    )]
    fn transition_reviewed_run<Event>(
        &self,
        user: &MacroUserIdStr<'static>,
        from: &[RunStatus],
        to: RunStatus,
        error: Option<&str>,
        error_kind: Option<RunErrorKind>,
        held: Option<RunLease>,
        event: Event,
    ) -> impl Future<Output = Result<Option<ReviewedRun>>> + Send
    where
        Event: FnOnce(&ReviewedRun) -> Option<PendingNotification> + Send;

    /// Cancel the user's run while it plans or writes: move it to
    /// `dismissed` ("Cancelled"), dropping its lease. A write's review settles
    /// in the same transaction: its rows still `importing`, parked ones too,
    /// go back to staged as cancelled, teammates' rows waiting on them are
    /// released, and the event `event` makes of the cancelled run is
    /// produced. Bounded like a fenced write: [`ImportError::LedgerBusy`]
    /// when the rows stay locked, and then nothing changed; a lost deadlock
    /// is tried again, a few times, as a fresh transaction (so `event` may
    /// run more than once, its event produced only by the attempt that
    /// commits). Returns the cancelled run, or `None` when nothing was
    /// planning or writing.
    fn cancel_reviewed_run<Event>(
        &self,
        user: &MacroUserIdStr<'static>,
        event: Event,
    ) -> impl Future<Output = Result<Option<CancelledRun>>> + Send
    where
        Event: Fn(&ReviewedRun) -> Option<PendingNotification> + Send + Sync;

    /// The user's "Notion" folder, once an import has made one.
    fn root_folder(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<Uuid>>> + Send;

    /// The user's persistent owner-only mirror root.
    fn personal_root_folder(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<Uuid>>> + Send;

    /// Replace the mirror root and clear its old path identities.
    fn set_personal_root_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// The folder recorded for a source path in the current personal mirror.
    fn personal_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        path: &[String],
    ) -> impl Future<Output = Result<Option<Uuid>>> + Send;

    /// Record a personal subfolder's path identity.
    fn set_personal_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        path: &[String],
        folder: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Mark `source`'s run, `running` and held by `owner`, as planned by plan
    /// attempt `plan` (in `plan_summary`, which a new plan's start clears),
    /// only while `held` (its owner and attempt) still holds it. Returns
    /// whether it was marked.
    fn begin_plan_summary(
        &self,
        user: &MacroUserIdStr<'static>,
        source: crate::models::ImportSource,
        held: RunLease,
        plan: Uuid,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Set the inventory-wide totals plan attempt `plan` read, only while
    /// the run is still `running` and marked as planned by it
    /// ([`begin_plan_summary`](Self::begin_plan_summary)): a plan cancelled
    /// and replaced, or one another attempt took over (`attempt`), writes
    /// nothing. Returns whether they were set.
    fn set_inventory_summary(
        &self,
        user: &MacroUserIdStr<'static>,
        source: crate::models::ImportSource,
        plan: Uuid,
        attempt: RunAttempt,
        summary: serde_json::Value,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Stage `rows` as `source`'s plan, as
    /// [`NotionPlanRepo::replace_plan`] does, only while the run is
    /// `running` and still marked as planned by plan attempt `plan`
    /// ([`begin_plan_summary`](Self::begin_plan_summary)) and held by
    /// `attempt`, checked under the run's row lock in the staging
    /// transaction: a plan another plan replaced, or whose run another
    /// attempt adopted, stages and drops nothing. `None` when it was not
    /// staged.
    fn replace_drive_plan(
        &self,
        user: &MacroUserIdStr<'static>,
        source: crate::models::ImportSource,
        plan: Uuid,
        attempt: RunAttempt,
        rows: &[PlanRow],
    ) -> impl Future<Output = Result<Option<Vec<ImportEntity>>>> + Send;

    /// Whether `attempt` still holds `source`'s run, `importing`.
    fn holds_attempt(
        &self,
        user: &MacroUserIdStr<'static>,
        source: crate::models::ImportSource,
        attempt: RunAttempt,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Mark Drive row `row` failed with `error` (back to `staged`), fenced
    /// like [`publish_drive_copy`](Self::publish_drive_copy) in one
    /// transaction: the run row locked and still `importing` under
    /// `attempt`, then the row updated. [`DriveRowFailure::Superseded`] when
    /// another attempt holds the run, [`DriveRowFailure::NotImporting`] when
    /// the row is not `importing`; neither changes anything.
    fn fail_drive_row(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        row: Uuid,
        error: &str,
    ) -> impl Future<Output = Result<DriveRowFailure>> + Send;

    /// [`remove_superseded_drive_copy`](Self::remove_superseded_drive_copy)
    /// without the attempt fence, for a writer that found itself superseded
    /// right after creating `document`, a sweep, or the reaper. The rules
    /// are the same: see [`StaleCopyOutcome`].
    fn discard_stale_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        row: Uuid,
        document: Uuid,
    ) -> impl Future<Output = Result<StaleCopyOutcome>> + Send;

    /// Clear `user`'s Drive run's `stale_sweep` flag when no copy of theirs
    /// is left to resolve. Returns whether it was cleared.
    fn finish_stale_sweep(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Unresolved stale Drive copies: earlier generations of imported rows
    /// settled on another copy, and copies a renewal carried over, for
    /// `user`, or (without one) for owners flagged for a sweep with no Drive
    /// write running, at most `limit`.
    fn stale_drive_copies(
        &self,
        user: Option<&MacroUserIdStr<'static>>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<StaleCopy>>> + Send;

    /// Reserve generation `generation` (a `WrittenKind::Document` marker
    /// with that object, naming `document`) of Drive row `row` for `attempt`
    /// before its copy is created, in one transaction fenced like
    /// [`publish_drive_copy`](Self::publish_drive_copy) (run, then ledger
    /// row). [`DriveReservation::Taken`] when that generation was reserved
    /// before (by an earlier attempt, which may still create it): the caller
    /// takes the next one. The marker keeps `fingerprint`, what the copy is
    /// created as, which a stale copy must still match to be removed. With
    /// `ours` (this write reserved it before, and files it again elsewhere)
    /// only the fingerprint is updated.
    #[expect(
        clippy::too_many_arguments,
        reason = "one fenced reservation of one generation"
    )]
    fn reserve_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        row: Uuid,
        generation: &str,
        document: Uuid,
        fingerprint: &CopyFingerprint,
        ours: bool,
    ) -> impl Future<Output = Result<DriveReservation>> + Send;

    /// Publish a Drive copy and settle its row in one transaction, fenced on
    /// `attempt`: locks the run row, then the ledger row, then the document,
    /// and changes anything only while the run is `importing` with
    /// `attempt_id = attempt`, the row is `importing`, and `copy.document` is the row's
    /// latest `WrittenKind::Document` marker. With `copy.publish` the
    /// document must be the user's, untrashed and not ready, and becomes
    /// ready at `copy.location`; without it, it must already be ready.
    /// Returns whether it settled; `false` changed nothing (superseded).
    fn publish_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        copy: &DriveCopy,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Resolve stale Drive copy `document` of row `row` (see
    /// [`StaleCopyOutcome`]) while the run is `importing` under `attempt`
    /// (else [`StaleCopyOutcome::Waiting`], nothing changed).
    fn remove_superseded_drive_copy(
        &self,
        user: &MacroUserIdStr<'static>,
        attempt: RunAttempt,
        row: Uuid,
        document: Uuid,
    ) -> impl Future<Output = Result<StaleCopyOutcome>> + Send;

    /// Record a destination relocation for the item's import report.
    fn record_personal_relocation(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        folder: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Persist a newly created shared branch, replacing an unshared old branch's pointer.
    fn set_shared_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        folder: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Explain a new folder kept separate from an existing visibility branch.
    fn record_separate_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        folder: Uuid,
        reason: FolderSeparation,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Record `folder` as the user's "Notion" folder.
    fn set_root_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Send the user's workspace plan rows still `importing` back to staged
    /// with `reason`, unless a write is running for them or they wait on a
    /// teammate's row still being written. Rows waiting on a teammate's row
    /// that stopped go back too. Returns how many moved.
    fn settle_importing(
        &self,
        user: &MacroUserIdStr<'static>,
        reason: &str,
    ) -> impl Future<Output = Result<u64>> + Send;
}

/// What workspace writes created for each ledger row, recorded as they go so
/// a resumed write reuses it instead of creating it again.
pub trait WrittenObjects: Send + Sync + 'static {
    /// Count durable output markers for completed, caller-owned Notion rows.
    fn confirmed_notion_writes(
        &self,
        user: &MacroUserIdStr<'static>,
        import_ids: &[Uuid],
    ) -> impl Future<Output = Result<crate::models::ConfirmedNotionWrites>> + Send;

    /// Clear only this owned source's consecutive reservation failure receipts.
    fn clear_database_reservation_failures(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Atomically replace only this active source review's outage snapshot.
    /// The expected payload fences stale reads; output/ordinary/terminal facts survive.
    fn replace_database_outage(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        review_id: Uuid,
        expected: Option<&str>,
        facts: &[WrittenObject],
    ) -> impl Future<Output = Result<()>> + Send;

    /// Replace only this owned review's dependency consent. The selected ids
    /// must be a subset of its staged source ids; created-object markers stay immutable.
    fn replace_dependency_inclusions(
        &self,
        user: &MacroUserIdStr<'static>,
        review: Uuid,
        import_ids: &[Uuid],
        included: &[Uuid],
    ) -> impl Future<Output = Result<()>> + Send;

    /// Persist a task notice once by task id, so resumed writes do not inflate report counts.
    fn record_task_notice(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        task_id: Uuid,
        reason: TaskImportNoticeReason,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Count valid typed notices only for these owned ledger items; malformed payloads fail.
    fn task_notice_counts(
        &self,
        user: &MacroUserIdStr<'static>,
        import_ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<TaskImportNoticeCount>>> + Send;

    /// Clear only this owned source's notice records after a Shared re-review.
    fn clear_task_notices(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Read the imported source holder's exact table marker, scoped to this user
    /// or team. The caller must first verify current database view access.
    fn database_mapping(
        &self,
        user: &MacroUserIdStr<'static>,
        source: &NotionId,
        database: Uuid,
        view: Option<&NotionId>,
    ) -> impl Future<Output = Result<Option<RecordedDatabaseMapping>>> + Send;

    /// Retain distinct fidelity losses on a plan row across attempts.
    fn record_warnings(
        &self,
        user: &MacroUserIdStr<'static>,
        import_id: Uuid,
        warnings: &[crate::models::FidelityWarning],
    ) -> impl Future<Output = Result<()>> + Send;

    /// Everything recorded for the user's ledger rows `import_ids`.
    fn written(
        &self,
        user: &MacroUserIdStr<'static>,
        import_ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<WrittenObject>>> + Send;

    /// Record `objects` for the user's ledger rows. An object already
    /// recorded under the same row, kind and Notion object keeps its earlier
    /// id. Returns what is recorded for each of `objects` afterwards.
    fn record_written(
        &self,
        user: &MacroUserIdStr<'static>,
        objects: &[WrittenObject],
    ) -> impl Future<Output = Result<Vec<WrittenObject>>> + Send;
}

/// Whether a source's import is rolled out to a user. Object-safe
/// (`#[async_trait]`) so the import service holds it without a type
/// parameter.
#[async_trait::async_trait]
pub trait ImportRollout: Send + Sync + 'static {
    /// Whether `user` may plan an import from `source`.
    async fn enabled_for(
        &self,
        user: &MacroUserIdStr<'static>,
        source: crate::models::ImportSource,
    ) -> bool;
}

/// Whether Macro can read a source's REST API for a user through any
/// connection, connected or not. An app the connector catalog lists for MCP
/// only (or not at all) never gives an import API access. Object-safe
/// (`#[async_trait]`) so the import service holds it without a type
/// parameter.
#[async_trait::async_trait]
pub trait SourceApiAccess: Send + Sync + 'static {
    /// Whether connecting `source`'s app could let `user` import from it.
    async fn reachable(
        &self,
        user: &MacroUserIdStr<'static>,
        source: crate::models::ImportSource,
    ) -> anyhow::Result<bool>;
}

/// The API access of a host that does not ask: every source's API is
/// reachable, and a missing connection is "not connected".
pub struct EveryApiReachable;

#[async_trait::async_trait]
impl SourceApiAccess for EveryApiReachable {
    async fn reachable(
        &self,
        _user: &MacroUserIdStr<'static>,
        _source: crate::models::ImportSource,
    ) -> anyhow::Result<bool> {
        Ok(true)
    }
}

/// The rollout of a host with no feature flag client: imports waiting on a
/// flag ([`ImportSource::rollout_flag`]) are off for everyone, every other
/// import is on.
///
/// [`ImportSource::rollout_flag`]: crate::models::ImportSource::rollout_flag
pub struct ImportsOff;

#[async_trait::async_trait]
impl ImportRollout for ImportsOff {
    async fn enabled_for(
        &self,
        _user: &MacroUserIdStr<'static>,
        source: crate::models::ImportSource,
    ) -> bool {
        source.rollout_flag().is_none()
    }
}

/// What makes one CRM create safe to repeat: the same source object, created
/// for the same team, carries the same request, so a retry after a create whose
/// answer was lost, or a teammate taking over a stopped write, gets back the
/// record the first create made instead of a second one. CRM keeps a receipt
/// per request (`crm_import_requests`) and refuses a request whose team is not
/// the caller's current team.
///
/// Its id is `UUIDv5(namespace: team id, name: "<source>:<ledger key>")`,
/// for example `hubspot:248109388:pipeline:default`. Changing the source's
/// serialized name, its ledger key format or this derivation strands every
/// receipt made before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CrmCreateRequest {
    team: Uuid,
    id: Uuid,
}

impl CrmCreateRequest {
    /// The request for the source object `key` (its ledger key) of `source`,
    /// written into `team`'s CRM.
    pub fn for_object(team: Uuid, source: crate::models::ImportSource, key: &str) -> Self {
        Self {
            team,
            id: Uuid::new_v5(&team, format!("{}:{key}", source.as_ref()).as_bytes()),
        }
    }

    /// The team whose CRM the request writes.
    pub fn team(self) -> Uuid {
        self.team
    }

    /// The request id CRM keys the create by.
    pub fn as_uuid(self) -> Uuid {
        self.id
    }
}

/// What kind of CRM record a request is looked up for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmRecordKind {
    /// A company.
    Company,
    /// A contact.
    Contact,
    /// A deal's pipeline entry.
    DealEntry,
}

/// What a CRM create request made before, read ahead of any natural key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmRequested {
    /// Nothing yet: look for an existing record, then create.
    Fresh,
    /// A contact whose further addresses were not all added: create again to
    /// finish it.
    Unfinished(Uuid),
    /// The record it made, as it is now (its merge survivor).
    Made(Uuid),
    /// The record it made was deleted since, or the user can no longer see
    /// it; it is not made again.
    Unavailable,
    /// The user's team is not the one the request was planned for: their
    /// membership changed since. Nothing was read or written.
    TeamChanged,
}

/// What a natural-key lookup (a company's domain, a contact's primary
/// address) found in the team an import is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmMatch {
    /// The team's record holding the key.
    Existing(Uuid),
    /// No record of the team holds it.
    Missing,
    /// The user's team is not the one the import is written for: nothing
    /// was looked up.
    TeamChanged,
}

/// A CRM record an import recorded: the marker a stopped write journaled,
/// or the copy a teammate's write linked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmTarget {
    /// A company.
    Company(Uuid),
    /// A contact.
    Contact(Uuid),
    /// A pipeline.
    Pipeline(Uuid),
    /// A deal's entry of `pipeline`.
    DealEntry {
        /// The pipeline holding the entry.
        pipeline: Uuid,
        /// The entry's row.
        entry: Uuid,
    },
}

/// What a recorded CRM record is now, read through CRM the way a receipt's
/// replay reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmResolved {
    /// The record as it is now: a company or contact merged away is its
    /// survivor.
    Live(Uuid),
    /// Deleted, trashed, or no longer visible to the user; it is reported
    /// unavailable, never made again.
    Unavailable,
    /// The user's team is not the one the import is written for.
    TeamChanged,
}

/// What a CRM create got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmCreated {
    /// The record this call made.
    Created(Uuid),
    /// The record the request made before, as it is now (its merge
    /// survivor).
    Replayed(Uuid),
    /// The contact the request made before but did not finish, finished now.
    Resumed(Uuid),
    /// A company: the one already holding its domain.
    Matched(Uuid),
    /// The record the request made before was deleted since, or the user can
    /// no longer see it; it is not made again.
    Unavailable,
    /// The user's team is not the one the request was planned for: their
    /// membership changed since. Nothing was written.
    TeamChanged,
}

/// CRM held a record the import needed past its lock timeout, or lost a
/// deadlock: retry later. The CRM writer returns it in place of CRM's own
/// error so the import can tell contention from other CRM failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("crm records are busy; retry later")]
pub struct CrmContended;

/// A team's CRM as a CRM import writes it.
/// A Drive filing the guard refused because its destination would reach
/// someone besides the owner (granted between the check and the write). The
/// import files the item in a private folder instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the destination folder is shared, so a private import cannot be filed there")]
pub struct PrivateFilingRefused;

/// One attempt on a run (`import_run.attempt_id`): new each time a process
/// takes the run, adopts it or is admitted to retry it, so a writer that
/// lost the run can tell however the run came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunAttempt(pub Uuid);

/// What a Drive copy is created as, recorded with its generation's
/// reservation: a stale copy is removed only while it still is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CopyFingerprint {
    /// The document's name, exactly as created.
    pub name: String,
    /// The folder it is filed in; `None` at the top.
    pub folder: Option<Uuid>,
    /// For a file, the digest of the bytes it is created from
    /// (`documents_core::content::content_sha`): it is removed only while
    /// its one version is still those bytes. A Doc has none and is never
    /// removed (its body can be edited while it is Pending).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

/// A stale Drive copy to resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleCopy {
    /// Whose import it is.
    pub user: MacroUserIdStr<'static>,
    /// The ledger row.
    pub row: Uuid,
    /// The copy.
    pub document: Uuid,
}

/// What resolving a stale Drive copy did. A copy is resolved only once its
/// row is `imported` on a different copy (a committed replacement), no row
/// links it, and it is an earlier generation of the row (or a copy a
/// renewal carried over), with a recorded fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleCopyOutcome {
    /// The copy was as the import made it and is in its owner's trash,
    /// whole: they can restore it, and the trash's expiry purges it.
    Trashed,
    /// Not provably as the import made it: the owner renamed, moved,
    /// trashed or saved it again, or it is a Doc (whose body may have been
    /// edited). It is theirs now and is kept for good.
    Kept,
    /// No document has the id (not created, or not yet): the copy stays a
    /// candidate until its reservation is an hour old.
    Absent,
    /// Not resolvable now (no committed replacement yet, or the run is
    /// another attempt's): left as it is.
    Waiting,
}

/// What reserving a Drive copy's generation did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveReservation {
    /// The generation is this attempt's to create.
    Reserved,
    /// The generation was reserved before; take the next one.
    Taken,
    /// The row is not `importing`; nothing changed.
    NotImporting,
    /// Another attempt holds the run; nothing changed.
    Superseded,
}

/// What a fenced Drive row failure did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveRowFailure {
    /// The row is marked failed.
    Marked,
    /// The row was not `importing`; nothing changed.
    NotImporting,
    /// Another attempt holds the run; nothing changed.
    Superseded,
}

/// A Drive copy to settle: the ledger row, its document, and whether this
/// settlement also publishes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriveCopy {
    /// The ledger row.
    pub row: Uuid,
    /// The document the row's latest generation marker names.
    pub document: Uuid,
    /// `import_entity.entity_type` for the row.
    pub entity_type: &'static str,
    /// Mark the document ready (it is Pending), or require it ready.
    pub publish: bool,
    /// Where its content is stored.
    pub location: documents_core::content::DocumentContentLocation,
}

/// Where an earlier attempt left the document a Drive row writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveTarget {
    /// Nothing is there: read the item from Drive and create it.
    Free,
    /// The user's own document is there with its content ready: the row is
    /// done without reading Drive again.
    Complete,
    /// The user's copy is in their trash: it is theirs to restore or empty,
    /// so the row waits.
    Trashed,
    /// The user's document is there and its content is stored, but it was
    /// never published (an attempt stopped in between): publish it in place
    /// with the row's settlement, without reading Drive, while `folder` (the
    /// folder it is in, `None` at the top) reaches no one but the owner.
    Stored {
        /// The folder the document is in.
        folder: Option<Uuid>,
    },
    /// An attempt left something unfinished that is not known to be whole:
    /// the user's document whose content never became ready, or content
    /// stored for a document that was removed. It is kept: the item is
    /// written again under a new id, and the old one removed (fenced) only
    /// once the row points at the new copy.
    Unfinished,
}

/// Writes a Google Drive import into the user's own Macro through the
/// project and document services, with the importing user's permissions.
/// Object-safe so the import service holds it without a type parameter.
/// Documents and files take the ledger-derived `id`; before reading Drive
/// for one, the import asks [`prepare_target`](Self::prepare_target) what an
/// interrupted attempt left under it.
#[async_trait::async_trait]
pub trait DriveImportWriter: Send + Sync + 'static {
    /// What is under document `id` now. Reads only: nothing is removed. A
    /// document anyone else owns is an error.
    async fn prepare_target(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> anyhow::Result<DriveTarget>;

    /// The name a copy of Drive item `name` is created with: as it is for a
    /// Doc (`file_type` `None`), without the file type's extension for a
    /// file. Recorded in the copy's fingerprint.
    fn copy_name(&self, name: &str, file_type: Option<model_file_type::FileType>) -> String;

    /// The Macro file type a Drive file with this name is stored as, or
    /// `None` when Macro cannot store it (markdown included: Docs are the
    /// only markdown an import makes).
    fn file_type(&self, name: &str) -> Option<model_file_type::FileType>;

    /// The longest name, in graphemes, the service that makes a folder
    /// (`folder`) or a document takes.
    fn name_limit(&self, folder: bool) -> usize;

    /// Create a folder, inside `parent` when given. Returns its id.
    async fn create_folder(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        parent: Option<Uuid>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid>;

    /// Whether anyone but its owner can reach `folder` or an ancestor: a
    /// grant to anyone else, or a public or team link (a link viewer can
    /// share the folder on), so a document filed there would reach them.
    async fn folder_is_shared(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool>;

    /// Whether `folder` still exists for the user.
    async fn folder_exists(
        &self,
        user: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool>;

    /// Create markdown document `id` in `folder` when given, keeping the
    /// source's `dates` when known, with its content stored and the document
    /// left Pending: the import publishes it together with settling its row.
    /// A failure leaves whatever was made for recovery, never removing it.
    /// Fails when `id` is taken: call [`prepare_target`](Self::prepare_target)
    /// first.
    #[allow(clippy::too_many_arguments)]
    async fn create_markdown(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid>;

    /// Create file document `id` of `file_type` (from [`Self::file_type`])
    /// from `bytes`, in `folder` when given, keeping `dates` when known, left
    /// Pending like [`create_markdown`](Self::create_markdown). Fails when
    /// `id` is taken: call [`prepare_target`](Self::prepare_target) first.
    #[allow(clippy::too_many_arguments)]
    async fn create_file(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        file_type: model_file_type::FileType,
        bytes: Vec<u8>,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid>;
}

/// A team's CRM as a HubSpot import writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrmTeam {
    /// The team whose CRM receives the records.
    pub team_id: Uuid,
    /// Its members, for matching source owners.
    pub members: Vec<CrmMember>,
}

/// A team member source owners are matched against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrmMember {
    /// Login email, lowercased; matched against the owner's email.
    pub email: String,
    /// The Macro user id the matched owner is stored as.
    pub user_id: String,
}

/// A contact to create in the team's CRM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCrmContact {
    /// Display name.
    pub name: String,
    /// Email addresses, primary first; may be empty.
    pub emails: Vec<String>,
    /// The CRM company to file it under, when its source company was imported.
    pub company: Option<Uuid>,
}

/// Where a deal stands, as a Sales pipeline's Outcome records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DealOutcome {
    /// Still open.
    Open,
    /// Closed won.
    Won,
    /// Closed lost.
    Lost,
}

/// A deal to add as an entry of an imported pipeline.
#[derive(Debug, Clone, PartialEq)]
pub struct NewDealEntry {
    /// The CRM company the entry tracks.
    pub company: Uuid,
    /// The deal's name.
    pub name: String,
    /// Stage label, one of the pipeline's stages.
    pub stage: Option<String>,
    /// Outcome.
    pub outcome: DealOutcome,
    /// Amount.
    pub amount: Option<f64>,
    /// ISO 4217 code Macro supports, for `amount`.
    pub currency: Option<String>,
    /// Close date, `YYYY-MM-DD`.
    pub close_date: Option<String>,
    /// The owning team member's Macro user id.
    pub owner: Option<String>,
    /// The deal's URL in its source; unique per deal, so it is the entry's
    /// identity on resume.
    pub link: String,
}

/// Writes a CRM import (HubSpot, Attio) into the team's CRM through the CRM services,
/// with the importing user's permissions. Object-safe so the import service
/// holds it without a type parameter.
#[async_trait::async_trait]
pub trait CrmImportWriter: Send + Sync + 'static {
    /// The user's team, when they may use its CRM.
    async fn crm_team(&self, user: &MacroUserIdStr<'static>) -> anyhow::Result<Option<CrmTeam>>;
    /// The domain CRM keys a company by, or `None` when CRM would not
    /// accept `raw` as a company domain (a personal email provider, not a domain).
    fn company_domain(&self, raw: &str) -> Option<String>;
    /// Whether a Sales pipeline amount may carry this currency code.
    fn supports_currency(&self, code: &str) -> bool;
    /// `team`'s company for `domain`, including hidden ones, looked up only
    /// while `team` is still the user's.
    async fn company_by_domain(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        domain: &str,
    ) -> anyhow::Result<CrmMatch>;
    /// Create a company; `domain` was accepted by [`Self::company_domain`].
    /// A repeated `request` returns the company the first one made.
    async fn create_company(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        domain: Option<&str>,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated>;
    /// `team`'s contact holding `email` as any of its addresses, looked up
    /// only while `team` is still the user's.
    async fn contact_by_email(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        email: &str,
    ) -> anyhow::Result<CrmMatch>;
    /// Create a contact with every address it can take. A repeated `request`
    /// returns the contact the first one made.
    async fn create_contact(
        &self,
        user: &MacroUserIdStr<'static>,
        contact: &NewCrmContact,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated>;
    /// Create a company-tracking pipeline with these stages, in order, and
    /// the fields deal entries fill. A repeated `request` returns the pipeline
    /// the first one made, with what it did not get to set.
    async fn create_deal_pipeline(
        &self,
        user: &MacroUserIdStr<'static>,
        name: &str,
        stages: &[String],
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated>;
    /// The entries of `pipeline` tracking `company`, by the deal link each
    /// carries: deals a stopped write already added. Read once per company
    /// and pipeline per write.
    async fn deal_entries(
        &self,
        user: &MacroUserIdStr<'static>,
        pipeline: Uuid,
        company: Uuid,
    ) -> anyhow::Result<HashMap<String, Uuid>>;
    /// Add a deal as a pipeline entry. A repeated `request` returns the entry
    /// the first one added.
    async fn add_deal_entry(
        &self,
        user: &MacroUserIdStr<'static>,
        pipeline: Uuid,
        deal: &NewDealEntry,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated>;
    /// What `request` made before, if anything (a deal entry's in
    /// `pipeline`); looked up before any natural key.
    async fn requested(
        &self,
        user: &MacroUserIdStr<'static>,
        kind: CrmRecordKind,
        request: CrmCreateRequest,
        pipeline: Option<Uuid>,
    ) -> anyhow::Result<CrmRequested>;
    /// What `target`, recorded for `team` by a stopped write or a
    /// teammate's link, is now. Asked before such a record is reused, so a
    /// trashed pipeline, a deleted record or a merged company is never
    /// filed as live.
    async fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        target: CrmTarget,
    ) -> anyhow::Result<CrmResolved>;
}

#[cfg(test)]
mod test;
