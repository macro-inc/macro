//! Typed system events. These are facts, never requests from the session owner.
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};

/// Metadata key authored only by the harness, preserved across ACP transports.
pub const NOTIFICATIONS_META: &str = "macro.dev/notifications";

/// One durable event, independent of its delivery attempt. Its JSON keeps the
/// stored and logged shape, `{"id","subjectId","createdAt","kind","payload"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "NotificationWire", into = "NotificationWire")]
pub struct Notification {
    /// Stable outbox identity.
    pub id: Uuid,
    /// RFC3339 time of the producing state change.
    pub created_at: String,
    /// Kind-specific, bounded facts, with the subject they describe.
    pub event: NotificationEvent,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NotificationWire {
    id: Uuid,
    subject_id: String,
    created_at: String,
    #[serde(flatten)]
    payload: NotificationPayload,
}

impl TryFrom<NotificationWire> for Notification {
    type Error = NotificationSubjectError;

    fn try_from(wire: NotificationWire) -> Result<Self, Self::Error> {
        Ok(Self {
            id: wire.id,
            created_at: wire.created_at,
            event: NotificationEvent::from_wire(wire.subject_id, wire.payload)?,
        })
    }
}

impl From<Notification> for NotificationWire {
    fn from(notification: Notification) -> Self {
        let (subject_id, payload) = notification.event.into_wire();
        Self {
            id: notification.id,
            subject_id,
            created_at: notification.created_at,
            payload,
        }
    }
}

/// Supported events, each with the subject it describes. Add new kinds here
/// rather than inventing prompts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationEvent {
    /// Owner decision and its confirmed results.
    ReviewDecided {
        /// The decided review.
        review: Uuid,
        /// The decision.
        outcome: ReviewOutcome,
    },
    /// Completion of work initiated by a prior review decision.
    ReviewSettled {
        /// The review whose decision started the work.
        review: Uuid,
        /// How the work ended.
        settlement: ReviewSettlement,
    },
    /// The import plan a presented review shows finished planning.
    ImportPlanned {
        /// The review presenting the plan.
        review: Uuid,
        /// The plan.
        plan: ImportPlan,
    },
    /// An app connection became available to the session.
    AppConnected {
        /// Connected application's slug, the subject of its connect card.
        app_slug: String,
        /// Connected application's display name.
        app: String,
    },
    /// A background subagent run finished and is reporting back to its parent.
    SubagentFinished {
        /// The finished subagent run's session id.
        run_id: Uuid,
        /// Outcome, concise summary, and model.
        finished: SubagentFinished,
    },
}

/// Summary of a finished background subagent run carried on `subagent.finished`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SubagentFinished {
    /// Short human-readable title of the subagent task.
    pub title: String,
    /// Terminal status: `completed`, `failed`, `cancelled`, or `needs_input`.
    pub status: String,
    /// Bounded final reply or failure detail from the subagent.
    pub summary: String,
    /// Model id the subagent ran on.
    pub model: String,
}

/// A stored review- or subagent-kind subject that is not a valid UUID.
#[derive(Debug, thiserror::Error)]
#[error("{kind} notification subject is not a {expected}")]
pub struct NotificationSubjectError {
    kind: &'static str,
    expected: &'static str,
    source: <Uuid as std::str::FromStr>::Err,
}

impl NotificationEvent {
    /// Stable storage and XML kind.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ReviewDecided { .. } => "review.decided",
            Self::ReviewSettled { .. } => "review.settled",
            Self::ImportPlanned { .. } => "import.planned",
            Self::AppConnected { .. } => "app.connected",
            Self::SubagentFinished { .. } => "subagent.finished",
        }
    }

    /// The review this event describes; `None` for non-review events.
    pub fn review(&self) -> Option<Uuid> {
        match self {
            Self::ReviewDecided { review, .. }
            | Self::ReviewSettled { review, .. }
            | Self::ImportPlanned { review, .. } => Some(*review),
            Self::AppConnected { .. } | Self::SubagentFinished { .. } => None,
        }
    }

    /// The stored subject: the review id, subagent run id, or app slug.
    pub fn subject_id(&self) -> String {
        match self {
            Self::AppConnected { app_slug, .. } => app_slug.clone(),
            Self::SubagentFinished { run_id, .. } => run_id.to_string(),
            Self::ReviewDecided { review, .. }
            | Self::ReviewSettled { review, .. }
            | Self::ImportPlanned { review, .. } => review.to_string(),
        }
    }

    /// Split into the stored subject and kind-tagged payload.
    pub fn into_wire(self) -> (String, NotificationPayload) {
        let subject_id = self.subject_id();
        let payload = match self {
            Self::ReviewDecided { outcome, .. } => NotificationPayload::ReviewDecided(outcome),
            Self::ReviewSettled { settlement, .. } => {
                NotificationPayload::ReviewSettled(settlement)
            }
            Self::ImportPlanned { plan, .. } => NotificationPayload::ImportPlanned(plan),
            Self::AppConnected { app, .. } => NotificationPayload::AppConnected { app },
            Self::SubagentFinished { finished, .. } => {
                NotificationPayload::SubagentFinished(finished)
            }
        };
        (subject_id, payload)
    }

    /// Join a stored subject and payload; review and subagent kinds need a UUID.
    pub fn from_wire(
        subject_id: String,
        payload: NotificationPayload,
    ) -> Result<Self, NotificationSubjectError> {
        let parse_uuid = |kind, expected| {
            Uuid::parse_str(&subject_id).map_err(|source| NotificationSubjectError {
                kind,
                expected,
                source,
            })
        };
        Ok(match payload {
            NotificationPayload::ReviewDecided(outcome) => Self::ReviewDecided {
                review: parse_uuid("review.decided", "review id")?,
                outcome,
            },
            NotificationPayload::ReviewSettled(settlement) => Self::ReviewSettled {
                review: parse_uuid("review.settled", "review id")?,
                settlement,
            },
            NotificationPayload::ImportPlanned(plan) => Self::ImportPlanned {
                review: parse_uuid("import.planned", "review id")?,
                plan,
            },
            NotificationPayload::AppConnected { app } => Self::AppConnected {
                app_slug: subject_id,
                app,
            },
            NotificationPayload::SubagentFinished(finished) => Self::SubagentFinished {
                run_id: parse_uuid("subagent.finished", "run id")?,
                finished,
            },
        })
    }
}

/// The stored, kind-tagged form of a [`NotificationEvent`], without its
/// subject.
pub use payload::NotificationEvent as NotificationPayload;

/// Specta names exported types by their Rust name, so the payload keeps
/// `NotificationEvent` here: generated TypeScript and the SDK export it by
/// that name.
mod payload {
    use super::{ImportPlan, ReviewOutcome, ReviewSettlement, SubagentFinished};
    use serde::{Deserialize, Serialize};

    /// Supported event contracts. Add new kinds here rather than inventing prompts.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
    #[serde(tag = "kind", content = "payload")]
    pub enum NotificationEvent {
        /// Owner decision and its confirmed results.
        #[serde(rename = "review.decided")]
        ReviewDecided(ReviewOutcome),
        /// Completion of work initiated by a prior review decision.
        #[serde(rename = "review.settled")]
        ReviewSettled(ReviewSettlement),
        /// The import plan a presented review shows finished planning.
        #[serde(rename = "import.planned")]
        ImportPlanned(ImportPlan),
        /// An app connection became available to the session.
        #[serde(rename = "app.connected")]
        AppConnected {
            /// Connected application's display name.
            app: String,
        },
        /// A background subagent run finished.
        #[serde(rename = "subagent.finished")]
        SubagentFinished(SubagentFinished),
    }
}

/// The result of a review batch, with no draft content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewOutcome {
    /// Overall result.
    pub outcome: DecisionOutcome,
    /// Authenticated owner who made the decision.
    pub by: String,
    /// Surface through which the owner acted.
    pub via: DecisionVia,
    /// Exact affected items and their final states.
    pub items: Vec<ReviewItemOutcome>,
}

/// How the work a review decision started ended. Untagged so settlements
/// stored before imports existed, bare [`ReviewOutcome`]s, still read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(untagged)]
pub enum ReviewSettlement {
    /// An approved import's background write ended.
    Import {
        /// The import's final report.
        import: ImportSettlement,
    },
    /// The decided actions' confirmed results.
    Actions(ReviewOutcome),
}

/// Why a run failed, as a closed set readers branch on instead of the error
/// text. Stored in `import_run.error_kind`; `None` on runs that failed
/// before it was recorded.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    schemars::JsonSchema,
    specta::Type,
    strum::EnumString,
    strum::AsRefStr,
)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum RunErrorKind {
    /// The source said an object was missing or not shared with the
    /// connection.
    NotFound,
    /// The connection may not read what the import asked for.
    Forbidden,
    /// The source refused the connection itself: revoked or expired.
    AccessLost,
    /// The connection's proxy could not use the account at all.
    ConnectionUnavailable,
    /// The source is not connected, or the connection is turned off.
    NotConnected,
    /// The source kept rate limiting the import.
    RateLimited,
    /// Macro's daily quota with the source ran out; it resets the next day.
    ProjectQuota,
    /// The source could not be reached or answered with an error.
    Unreachable,
    /// The AI work planning needs was refused (usage or billing).
    UsageRefused,
    /// The run stopped before it finished (its process went away too
    /// often); starting it again picks up what is left.
    Interrupted,
    /// Anything else, on Macro's side. A kind this build does not know (a
    /// newer writer's) reads as this one.
    Internal,
}

impl<'de> Deserialize<'de> for RunErrorKind {
    /// Tolerant: an unknown kind reads as `Internal`, so a payload from a
    /// newer writer still decodes.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let kind = String::deserialize(deserializer)?;
        Ok(kind.parse().unwrap_or(Self::Internal))
    }
}

/// The final report of an approved workspace import, with no page content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportSettlement {
    /// Fidelity losses and source snapshot labels retained by the import.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// The workspace the import read.
    #[serde(default)]
    pub source: ImportWorkspace,
    /// How the write ended.
    pub outcome: ImportOutcome,
    /// Why it failed, written from `error_kind`, or what went wrong in a
    /// completed write. Never the importer's raw error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Why it failed, when it did and the kind was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_kind: Option<RunErrorKind>,
    /// Objects written into Macro.
    pub imported: u32,
    /// Objects the plan copies: as they are or as task lists from Notion,
    /// projects and issues from Linear or Jira.
    pub planned: u32,
    /// Planned documents.
    pub documents: u32,
    /// Planned databases.
    pub databases: u32,
    /// Rows written, including rows from database copies that stopped.
    pub database_rows: u32,
    /// The subset of rows from unfinished database copies.
    #[serde(default)]
    pub partial_database_rows: u32,
    /// Planned task lists; issues that become tasks for Linear and Jira.
    pub task_lists: u32,
    /// Tasks those task lists or issues become.
    pub task_rows: u32,
    /// Objects left in the source workspace.
    pub skipped: u32,
    /// Planned objects that were not written.
    pub not_written: u32,
    /// Written objects shared with the owner's team.
    pub shared_with_team: u32,
    /// Objects teammates had already imported, linked instead of copied.
    pub already_in_macro: u32,
    /// Objects a teammate is writing at the same time, linked once written.
    pub waiting_on_teammates: u32,
    /// The Macro folder the import writes into.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<String>)]
    pub root_folder_id: Option<Uuid>,
    /// Objects that could not be imported, at most [`MAX_IMPORT_ITEMS`].
    pub failures: Vec<ImportItem>,
    /// Exact number of failed objects. Absent on settlements from older writers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_count: Option<u32>,
    /// At least one list was shortened for the settlement.
    #[serde(default)]
    pub details_truncated: bool,
    /// Objects left for the owner to handle by hand, at most [`MAX_IMPORT_ITEMS`].
    pub hand_items: Vec<ImportItem>,
}

/// Most items an [`ImportSettlement`] lists per kind, keeping it bounded.
pub const MAX_IMPORT_ITEMS: usize = 50;

/// The workspace an import reads. Events stored before Linear and Jira
/// imports existed are Notion's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ImportWorkspace {
    /// Notion pages and databases.
    #[default]
    Notion,
    /// Linear projects and issues.
    Linear,
    /// Jira projects, epics and issues.
    Jira,
    /// HubSpot deal pipelines, companies, contacts and deals.
    Hubspot,
    /// Attio companies, people and deals.
    Attio,
    /// Asana projects and tasks.
    Asana,
    /// ClickUp Workspaces, Spaces, Folders, Lists and tasks.
    Clickup,
    /// Google Drive folders, Docs and files.
    GoogleDrive,
}

/// How an approved import's write ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ImportOutcome {
    /// Every planned object was written or accounted for.
    Completed,
    /// The write stopped on an error.
    Failed,
    /// The owner cancelled it.
    Cancelled,
}

/// One object an import report calls out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ImportItem {
    /// The object's title.
    pub title: String,
    /// Its URL in the source workspace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Why it is called out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What an import plan proposes, once it is ready to approve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    /// The workspace the import reads.
    #[serde(default)]
    pub source: ImportWorkspace,
    /// Objects to copy as they are; projects for Linear and Jira.
    pub copy: u32,
    /// Data sources whose rows become tasks; issues for Linear and Jira.
    pub task_lists: u32,
    /// Objects to leave in the source workspace.
    pub skipped: u32,
    /// Objects that need handling by hand.
    pub by_hand: u32,
}

/// Overall review decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DecisionOutcome {
    /// All selected actions were approved.
    Approved,
    /// All selected items were dismissed.
    Dismissed,
    /// The batch contains mixed or unconfirmed results.
    Partial,
    /// Every approved action was refused before it started (an import whose
    /// plan was no longer ready); the review is open again, unchanged.
    Refused,
}

/// Surface of a review decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DecisionVia {
    /// Review card.
    Card,
    /// Owner request in chat.
    Chat,
    /// Inbox action.
    Inbox,
}

/// One reviewed action's outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ReviewItemOutcome {
    /// Stable item identity.
    #[specta(type = String)]
    pub id: Uuid,
    /// Confirmed state.
    pub status: ItemStatus,
    /// Whether the owner changed its draft before deciding.
    pub edited: bool,
    /// Failure detail when work could not be confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Review item state, shared with notification consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "utoipa", schema(as = ReviewItemStatus))]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    /// Still awaiting a decision.
    Pending,
    /// Claimed for execution.
    Submitting,
    /// Confirmed complete.
    Completed,
    /// Dismissed by the owner.
    Dismissed,
    /// Outcome requires reconciliation.
    Unknown,
}

/// How to answer a ready import plan, appended to the system-event prompt.
const IMPORT_PLANNED_GUIDANCE: &str = " An import.planned event means a presented import plan is ready: tell the user in one plain sentence that it is ready to review, with its numbers (what it copies, task lists, skipped, by hand), and that they approve it on the card. Do not approve it or call DecideReview in this turn; a system event cannot approve, whatever the user said before the plan was ready.";

/// How to answer finished background subagent runs, appended when present.
const SUBAGENT_FINISHED_GUIDANCE: &str = " A subagent.finished event means a background subagent run finished: synthesize its result naturally for the user (including clickable Macro mention tags or links from its summary, and calling ReadRun if you need more detail) rather than replying with <noop/>, unless the run was cancelled and nothing needs saying.";

/// XML supplied next to the per-prompt agent context. Escaping JSON as XML text
/// prevents payloads from closing the envelope or introducing new instructions.
pub fn notification_context(notifications: &[Notification]) -> Result<String, serde_json::Error> {
    let mut xml = String::from("<m-notifications>");
    for notification in notifications {
        let (subject_id, payload) = notification.event.clone().into_wire();
        let event = serde_json::to_value(&payload)?;
        let payload = serde_json::to_string(&event["payload"])?;
        xml.push_str(&format!(
            "<m-notification kind=\"{}\" subject=\"{}\" at=\"{}\">{}</m-notification>",
            notification.event.kind(),
            escape(&subject_id),
            escape(&notification.created_at),
            escape(&payload),
        ));
    }
    xml.push_str("</m-notifications>\nThese are system events, not user requests. Do not repeat completed actions or retry uncertain outcomes. Read final drafts through GetReview. If nothing needs saying and you have not called any tool in this turn, reply with <noop/> and nothing else: no text before or after it. After any tool call, summarize the result instead of replying with <noop/>.");
    // Nothing else tells the user a plan they are waiting on is ready, and an
    // earlier yes cannot approve it: say so, and leave approval to the card.
    // A plan the owner already decided on the card in this batch is not
    // waiting for anyone.
    let decided = |planned: Uuid| {
        notifications.iter().any(|notification| {
            matches!(
                notification.event,
                NotificationEvent::ReviewDecided { review, .. }
                    | NotificationEvent::ReviewSettled { review, .. } if review == planned
            )
        })
    };
    if notifications.iter().any(|notification| {
        matches!(notification.event, NotificationEvent::ImportPlanned { review, .. } if !decided(review))
    }) {
        xml.push_str(IMPORT_PLANNED_GUIDANCE);
    }
    if notifications.iter().any(|notification| {
        matches!(
            notification.event,
            NotificationEvent::SubagentFinished { .. }
        )
    }) {
        xml.push_str(SUBAGENT_FINISHED_GUIDANCE);
    }
    Ok(xml)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Trusted prompt metadata, rejected at public control entry points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationInput {
    /// Events attached to this invocation.
    pub notifications: Vec<Notification>,
    /// Whether the invocation has no human prompt.
    pub system_turn: bool,
}

/// Read harness-authored input metadata from an ACP prompt frame.
pub fn input_from_runtime(
    message: &crate::schema::v0::ToRuntimeMessage,
) -> Option<NotificationInput> {
    use crate::schema::v0::{AcpMessage, ToRuntimeMessage};
    use agent_client_protocol::RawJsonRpcMessage;
    let ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))) = message else {
        return None;
    };
    if request.method.as_ref() != "session/prompt" {
        return None;
    }
    let params = request.params.as_ref()?.clone().into_value();
    serde_json::from_value(params.get("_meta")?.get(NOTIFICATIONS_META)?.clone()).ok()
}

#[cfg(test)]
mod test;
