//! What makes a Notion workspace import resumable: the job recorded on its
//! run, and what a write already created.

use agent_session::domain::model::AgentSessionId;
use import_notion::domain::model::{ImportScope, NotionId};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::{NotionSharing, RunStatus};

/// The job a Notion run is doing, recorded on the run so another process can
/// pick it up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotionJob {
    /// Planning `scope`. Planning only reads, so it restarts from the top.
    Plan {
        /// What part of the workspace the plan covers.
        scope: ImportScope,
        /// Who the plan shares what it writes with.
        sharing: NotionSharing,
    },
    /// Planning all visible issues and groups in a connected tracker.
    TrackerPlan {
        /// Who sees the imported entities.
        sharing: NotionSharing,
    },
    /// Writing the plan tied to `review_id`.
    Write {
        /// The review that approved the plan.
        review_id: Uuid,
    },
}

/// A reviewed write the fence just started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartedWrite {
    /// The status it started from: `ready`, or `failed` for a retry.
    pub from: RunStatus,
    /// Whether a CRM write before it may have made records without create
    /// receipts: a retried failure this build's receipted lease did not
    /// stamp as the run's last update.
    pub unreceipted: bool,
    /// The `updated_at` the fence wrote. Only the take that follows it while
    /// it is still the run's last update holds this attempt: a later retry,
    /// or an older build's adoption or failure, moves it.
    pub at: chrono::DateTime<chrono::Utc>,
}

/// A Notion run whose process stopped holding it, now held by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedRun {
    /// Whose import it is.
    pub user: MacroUserIdStr<'static>,
    /// `running` (planning) or `importing` (writing).
    pub status: RunStatus,
    /// The job to resume; `None` when its process stopped before recording it.
    pub job: Option<NotionJob>,
    /// How many times the run has been adopted, this time included.
    pub adoptions: u16,
    /// The lease this adoption took.
    pub lease: crate::domain::ports::RunLease,
    /// Whether a holder before this adoption may have made CRM records
    /// without create receipts: the run's receipts marker does not name the
    /// lease this adoption took over, so a build from before receipts may
    /// have held it.
    pub unreceipted: bool,
}

/// A Notion run as a transition left it, with the review presenting it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewedRun {
    /// The run's new status.
    pub status: RunStatus,
    /// The run's error, when it has one.
    pub error: Option<String>,
    /// The review presenting the run and its session, once both are known.
    pub review: Option<RunReview>,
}

/// What a cancel that found the import's ledger rows locked tells the
/// caller: nothing changed, and cancelling again can succeed.
pub const CANCEL_BUSY: &str = "The import is busy; try cancelling again.";

/// A run its owner cancelled, and the users whose rows were waiting on the
/// rows its write left and went back to staged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancelledRun {
    /// The cancelled run.
    pub run: ReviewedRun,
    /// The users whose waiting rows were released.
    pub released: Vec<String>,
}

/// The review a Notion run is tied to, and the agent session presenting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunReview {
    /// The review.
    pub review_id: Uuid,
    /// The session the review is presented in.
    pub session_id: AgentSessionId,
}

/// Why importing a task omitted a property that would grant another user access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskImportNoticeReason {
    /// Assigning a teammate would expose a Personal task to that teammate.
    PersonalAssigneeOmitted,
}

/// A typed notice payload recorded once per task in the written-object ledger.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskImportNotice {
    /// The task whose imported property was omitted.
    pub task_id: Uuid,
    /// Why the property could not be applied.
    pub reason: TaskImportNoticeReason,
}

/// A validated count of one notice reason for an owned source item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskImportNoticeCount {
    /// The source ledger item.
    pub import_id: Uuid,
    /// The validated reason.
    pub reason: TaskImportNoticeReason,
    /// Distinct tasks carrying that notice.
    pub count: u32,
}

/// Canonical tagged outage payload prefix within the existing failure kind.
pub const NOTION_OUTAGE_PREFIX: &str = "{\"state\":\"notion_failure\",";

/// One thing a write created for a ledger row, recorded as it is created so
/// a resumed write reuses it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumString, strum::AsRefStr, strum::Display,
)]
#[strum(serialize_all = "snake_case")]
pub enum WrittenKind {
    /// A newer worker wrote an unrecognised prerequisite; stop this source safely.
    Unsupported,
    /// Bounded source retry/outage state or a terminal link outcome for this generation.
    DatabaseReservationFailure,
    /// This dependency was offered as excluded in a saved draft, keyed by review UUID.
    DependencyReviewed,
    /// Explicit inclusion approved for this review UUID, required on resumed writes too.
    DependencyIncluded,
    /// The folder a page with children became.
    Folder,
    /// The document a page became; minted before it is written.
    Document,
    /// Fingerprint of the import-produced body revision, keyed by destination document id.
    LinkBodyRevision,
    /// The database a data source became.
    Database,
    /// A saved view, keyed by the original view id.
    View,
    /// Reserved human-readable saved view name, recorded before creating it.
    ViewName,
    /// Durable fidelity fact recorded atomically with its completed object.
    Loss,
    /// That database's starter table.
    Table,
    /// That table's title column.
    TitleColumn,
    /// The database's columns were created (the id is the database).
    Schema,
    /// UUIDv5 fingerprint of reserved properties; date-shape facts are durable too.
    SchemaPlan,
    /// Fingerprint of display names and option metadata, for soft drift warnings.
    SchemaMetadata,
    /// Reserved select option identity and original label.
    ColumnOption,
    /// A stable Notion property id reserved as a DateRange column.
    DateRangeProperty,
    /// A data source row, by its Notion id, and the database row it became.
    Row,
    /// The folder holding a database's row bodies.
    BodiesFolder,
    /// The column linking each database row to its body.
    PageColumn,
    /// A row body, by the row's Notion id; minted before it is written.
    Body,
    /// The folder a task list became.
    TasksFolder,
    /// A task, by its row's Notion id; minted before it is written.
    Task,
    /// A task-property omission; object holds a serialized TaskImportNotice payload.
    TaskNotice,
    /// A relation column, by its Notion property name.
    Relation,
    /// A relation column whose rows are all linked, by property name.
    RelationLinked,
    /// The CRM company, contact, pipeline or pipeline entry a HubSpot object
    /// became; recorded as soon as CRM returns its id.
    CrmRecord,
}

/// One durable identity or planning fact: `kind` for ledger row `import_id` (and, for
/// per-row kinds, the Notion `object` it stands for) is Macro's `macro_id`.
/// Structural folders may also name a visibility branch in `object`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenObject {
    /// The ledger row it was written for.
    pub import_id: Uuid,
    /// What it is.
    pub kind: WrittenKind,
    /// The Notion row/property, folder branch, or typed task-notice JSON; empty for an own object.
    pub object: String,
    /// The Macro id.
    pub macro_id: Uuid,
}

impl WrittenObject {
    /// The ledger row's own object of `kind`.
    pub fn own(import_id: Uuid, kind: WrittenKind, macro_id: Uuid) -> Self {
        Self {
            import_id,
            kind,
            object: String::new(),
            macro_id,
        }
    }

    /// The object of `kind` for Notion row `row`.
    pub fn for_row(import_id: Uuid, kind: WrittenKind, row: &NotionId, macro_id: Uuid) -> Self {
        Self {
            import_id,
            kind,
            object: row.as_str().to_string(),
            macro_id,
        }
    }
}

/// What a row waiting on a teammate's copy says once that teammate's import
/// stopped before writing it.
pub const TEAMMATE_STOPPED: &str =
    "A teammate's import of this stopped before it finished. Import it again.";

/// What a CRM row waiting on a teammate's copy says once that teammate's
/// write imported it: the row is planned again to link it, which reads the
/// record as its own user.
pub const TEAMMATE_IMPORTED: &str = "A teammate imported this; plan it again to link it.";

/// Who writes a Notion object for the team, as seen by one ledger row.
///
/// The team keeps one copy of each object (`import_entity_team_object_key`):
/// the row holding the team's claim writes it, and every other teammate's row
/// links to that copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamClaim {
    /// This row holds the claim: write the object and share it.
    Held,
    /// Nobody holds a claim and this row does not take one: write a copy
    /// for the user only.
    Free,
    /// A teammate's copy exists: link to it.
    Linked {
        /// The teammate's entity.
        entity_id: String,
        /// Its type.
        entity_type: String,
    },
    /// A teammate is writing it now: wait for their row.
    Waiting {
        /// The teammate's ledger row.
        holder: Uuid,
    },
}
