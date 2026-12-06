//! Work log rows and their rules.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The longest summary, in characters. The table checks the same bound.
pub const MAX_SUMMARY_CHARS: usize = 2000;

/// The most entities one row links.
pub const MAX_LINKS: usize = 20;

/// The longest `detail` a row may carry, in bytes of JSON.
pub const MAX_DETAIL_BYTES: usize = 2048;

/// The most rows one page lists.
pub const MAX_PAGE: u8 = 100;

/// What kind of row it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "teammate_work_log_kind", rename_all = "snake_case")
)]
#[serde(rename_all = "camelCase")]
pub enum WorkLogKind {
    /// What the teammate says it did.
    Note,
    /// A person took over the teammate's computer.
    TakeOver,
    /// The person handed the computer back.
    HandBack,
    /// The teammate met a CAPTCHA; its runtime wrote this.
    Captcha,
    /// The teammate signed in to a site with a vault credential; its runtime
    /// wrote this.
    SignIn,
    /// The teammate changed its own layer (principles, persona); its runtime
    /// wrote this.
    SelfChange,
    /// Someone on the teammate's team asked to revert one of its self
    /// changes; Macro wrote this, and the teammate acts on it.
    RevertRequested,
    /// A landing's tests: how many passed and failed, or why it was
    /// untested; its runtime wrote this.
    Tests,
}

impl WorkLogKind {
    /// Whether the teammate's runtime may write rows of this kind: its notes,
    /// the CAPTCHAs and sign-ins its code saw, its self changes and its
    /// landings' tests. The rest are Macro's.
    pub fn runtime_writes(self) -> bool {
        matches!(
            self,
            Self::Note | Self::Captcha | Self::SignIn | Self::SelfChange | Self::Tests
        )
    }
}

/// What a row records: its kind, with that kind's facts. On the wire and in
/// storage it is `kind` and `detail`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum WorkLogEvent {
    /// What the teammate says it did, with any facts it adds.
    Note(NoteFacts),
    /// A person took over the teammate's computer.
    TakeOver(Driver),
    /// The computer went back to the teammate.
    HandBack(HandBack),
    /// The teammate met a CAPTCHA; its runtime wrote this.
    Captcha(CaptchaSeen),
    /// The teammate signed in to a site with a vault credential; its runtime
    /// wrote this.
    SignIn(SignedIn),
    /// The teammate changed its own layer; its runtime wrote this.
    SelfChange(SelfChange),
    /// A person on the team asked the teammate to revert a self change.
    RevertRequested(RevertRequest),
    /// A landing's tests; its runtime wrote this.
    Tests(TestsRun),
}

/// A change the teammate made to its own layer: what caused it and each
/// file, by its git blob before and after (`null`: it didn't exist). Its
/// summary says why. The teammate runtime writes it when it changes its
/// own layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SelfChange {
    /// What led to it, in the teammate's words.
    pub cause: String,
    /// The files it touched.
    pub files: Vec<ChangedFile>,
}

/// One file a self change touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChangedFile {
    /// Its path in the teammate's repository.
    pub path: String,
    /// Its blob before, when it existed.
    pub before: Option<String>,
    /// Its blob after, when it still exists.
    pub after: Option<String>,
}

/// A request to revert one of the teammate's self changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RevertRequest {
    /// The `self_change` row to revert.
    pub self_change: Uuid,
    /// The person who asked.
    pub by: MacroUserIdStr<'static>,
}

/// A landing's tests: `bun test`'s counts, or why it ran none. The land's
/// tests record in `packages/teammate/behavior/capabilities/heartbeat/land.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestsRun {
    /// The commit tested.
    pub sha: String,
    /// How it came out.
    pub outcome: TestsOutcome,
    /// Tests that passed.
    pub pass: u32,
    /// Tests that failed.
    pub fail: u32,
    /// Tests skipped.
    pub skip: u32,
    /// The names of failed tests, the first few (the detail stays under
    /// `MAX_DETAIL_BYTES`).
    pub failing: Vec<String>,
    /// Why there are no counts: untested, or no summary in the output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// How a landing's tests came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestsOutcome {
    /// The check passed.
    Passed,
    /// The check failed.
    Failed,
    /// The change needed tests it didn't have, so none ran.
    Untested,
}

/// A note's own facts, as the teammate names them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoteFacts(pub BTreeMap<String, String>);

/// Who drove the computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Driver {
    /// The person.
    pub driver_user_id: MacroUserIdStr<'static>,
}

/// How a take-over ended and the computer went back to the teammate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandBack {
    /// The person who drove.
    pub driver_user_id: MacroUserIdStr<'static>,
    /// Why it ended.
    pub reason: HandBackReason,
}

/// Why a take-over ended. A refused take-over never started, so it has no
/// hand-back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HandBackReason {
    /// The person handed it back.
    HandBack,
    /// The person went quiet and their lease lapsed.
    Lapsed,
    /// The teammate could not be kept paused, so the drive ended.
    Unpaused,
}

/// A CAPTCHA the teammate's runtime met.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CaptchaSeen {
    /// Its kind.
    pub challenge: CaptchaChallenge,
    /// How the solve came out.
    pub outcome: CaptchaOutcome,
}

/// A challenge the runtime solves as a token: `Challenge['kind']` in
/// `packages/teammate/behavior/capabilities/captcha/detect.ts`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum CaptchaChallenge {
    /// reCAPTCHA v2, checkbox or invisible.
    RecaptchaV2,
    /// reCAPTCHA v3.
    RecaptchaV3,
    /// Cloudflare Turnstile.
    Turnstile,
}

/// How a CAPTCHA came out: `SolveCaptchaResult['outcome']` in
/// `packages/teammate/behavior/capabilities/captcha/index.ts` (its run's
/// outcome, from `solve.ts` and `brain.ts`, or why no run started).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum CaptchaOutcome {
    /// The page took the token.
    Solved,
    /// The token is in the page, but the challenge is still shown.
    Injected,
    /// The owner is driving the screen.
    OwnerDriving,
    /// The token couldn't be placed, or the page showed the challenge again.
    StillChallenged,
    /// No challenge on the page.
    NoChallenge,
    /// A challenge the solver doesn't take.
    Unsupported,
    /// The tab went elsewhere while solving.
    PageChanged,
    /// The vendor could not solve it.
    Unsolvable,
    /// The vendor ran out of time.
    Timeout,
    /// The run's budget was spent.
    BudgetExceeded,
    /// The vendor failed.
    VendorError,
    /// The relay or the harness refused the solve.
    Refused,
    /// The solver ran but never solved.
    SolverFailed,
    /// Another solve holds the browser.
    Busy,
    /// The browser has no window or tab.
    BrowserUnavailable,
}

/// A sign-in with a vault credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SignedIn {
    /// The vault item used.
    pub item: String,
}

impl WorkLogEvent {
    /// Its kind.
    pub fn kind(&self) -> WorkLogKind {
        match self {
            Self::Note(_) => WorkLogKind::Note,
            Self::TakeOver(_) => WorkLogKind::TakeOver,
            Self::HandBack(_) => WorkLogKind::HandBack,
            Self::Captcha(_) => WorkLogKind::Captcha,
            Self::SignIn(_) => WorkLogKind::SignIn,
            Self::SelfChange(_) => WorkLogKind::SelfChange,
            Self::RevertRequested(_) => WorkLogKind::RevertRequested,
            Self::Tests(_) => WorkLogKind::Tests,
        }
    }

    /// The event a kind and its `detail` name; an error when the detail is
    /// not that kind's. A note's detail may be absent.
    pub fn from_parts(
        kind: WorkLogKind,
        detail: Option<serde_json::Value>,
    ) -> Result<Self, serde_json::Error> {
        let detail = match (kind, detail) {
            (WorkLogKind::Note, None) => serde_json::Value::Object(serde_json::Map::new()),
            (_, Some(detail)) => detail,
            (_, None) => serde_json::Value::Null,
        };
        serde_json::from_value(serde_json::json!({ "kind": kind, "detail": detail }))
    }

    /// Its `detail`, as stored.
    pub fn detail(&self) -> Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::Note(facts) => serde_json::to_value(facts),
            Self::TakeOver(driver) => serde_json::to_value(driver),
            Self::HandBack(hand_back) => serde_json::to_value(hand_back),
            Self::Captcha(captcha) => serde_json::to_value(captcha),
            Self::SignIn(signed_in) => serde_json::to_value(signed_in),
            Self::SelfChange(change) => serde_json::to_value(change),
            Self::RevertRequested(request) => serde_json::to_value(request),
            Self::Tests(tests) => serde_json::to_value(tests),
        }
    }
}

/// An entity a row touched.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityLink {
    /// Its type.
    pub entity_type: EntityType,
    /// Its id.
    pub entity_id: String,
}

/// What a runtime row named that the teammate cannot view: its task, or a
/// link of a type. Never an id: the refusal reaches the runtime and the
/// span, and the id may be someone's private entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusedLink {
    /// The `taskId`: a Macro task (a document), never a job of the runtime.
    Task,
    /// A link of this type.
    Entity(EntityType),
}

impl RefusedLink {
    /// Its name in a refusal and on a span: `task`, or the entity type.
    pub fn name(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Entity(entity_type) => entity_type.into(),
        }
    }
}

impl std::fmt::Display for RefusedLink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Task => formatter.write_str("task (taskId)"),
            Self::Entity(entity_type) => write!(formatter, "{entity_type} link"),
        }
    }
}

/// A row to write.
#[derive(Debug, Clone, PartialEq)]
pub struct NewWorkLog {
    /// Chosen by the writer, so a retry stores one row.
    pub id: Uuid,
    /// The teammate.
    pub agent: MacroUserIdStr<'static>,
    /// Its team.
    pub team_id: Uuid,
    /// The wake it was written in.
    pub wake_id: Option<Uuid>,
    /// The task it was about.
    pub task_id: Option<String>,
    /// What it records.
    pub event: WorkLogEvent,
    /// What happened, in plain words.
    pub summary: String,
    /// What it touched.
    pub links: Vec<EntityLink>,
    /// When it happened, when not now (a take-over read back later).
    pub occurred_at: Option<DateTime<Utc>>,
}

impl NewWorkLog {
    /// The row with its summary trimmed and its links deduplicated, when it
    /// keeps the rules.
    pub fn validated(mut self) -> Result<Self, WorkLogError> {
        let summary = self.summary.trim();
        if summary.is_empty() || summary.chars().count() > MAX_SUMMARY_CHARS {
            return Err(WorkLogError::InvalidInput(format!(
                "a summary is 1 to {MAX_SUMMARY_CHARS} characters"
            )));
        }
        if summary.contains('\0') {
            return Err(WorkLogError::InvalidInput(
                "a summary cannot contain the NUL character".to_string(),
            ));
        }
        self.summary = summary.to_string();
        let detail = self.event.detail().map_err(|error| {
            WorkLogError::InvalidInput(format!("the detail does not fit its kind: {error}"))
        })?;
        if detail.to_string().len() > MAX_DETAIL_BYTES {
            return Err(WorkLogError::InvalidInput(format!(
                "detail is at most {MAX_DETAIL_BYTES} bytes"
            )));
        }
        let mut links = Vec::with_capacity(self.links.len());
        for link in self.links {
            if link.entity_id.trim().is_empty() {
                return Err(WorkLogError::InvalidInput(
                    "every link names an entity".to_string(),
                ));
            }
            if !links.contains(&link) {
                links.push(link);
            }
        }
        if links.len() > MAX_LINKS {
            return Err(WorkLogError::InvalidInput(format!(
                "a row links at most {MAX_LINKS} entities"
            )));
        }
        self.links = links;
        Ok(self)
    }
}

/// A stored row.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkLogEntry {
    /// Its id.
    pub id: Uuid,
    /// The wake it was written in.
    pub wake_id: Option<Uuid>,
    /// The task it was about, when the reader can see it.
    pub task_id: Option<String>,
    /// What it records: `kind` and `detail`.
    #[serde(flatten)]
    pub event: WorkLogEvent,
    /// What happened.
    pub summary: String,
    /// What it touched that the reader can see.
    pub links: Vec<EntityLink>,
    /// When it was written.
    pub occurred_at: DateTime<Utc>,
}

/// A page of a teammate's log, newest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkLogPage {
    /// The rows.
    pub entries: Vec<WorkLogEntry>,
    /// Where the next page starts; absent on the last page.
    pub next_cursor: Option<WorkLogCursor>,
}

/// Where a page continues: before this row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkLogCursor {
    /// When the last row returned was written.
    pub occurred_at: DateTime<Utc>,
    /// Its id.
    pub id: Uuid,
}

/// What a write did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// Stored.
    Written,
    /// The id was already the same teammate's row: nothing changed.
    Replayed,
}

/// Errors of the work log.
#[derive(Debug, thiserror::Error)]
pub enum WorkLogError {
    /// The request breaks a rule.
    #[error("{0}")]
    InvalidInput(String),
    /// The teammate or its row is not there for the caller.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The teammate cannot view a link or the task its runtime named.
    #[error("the teammate cannot see the {0} it named")]
    NotVisible(RefusedLink),
    /// The id belongs to another teammate's row.
    #[error("that id belongs to another row")]
    Conflict,
    /// The caller may not do this, whatever it names: a teammate asking for
    /// a revert, which only people do.
    #[error("{0}")]
    Forbidden(&'static str),
    /// Storage or another dependency failed.
    #[error("internal work log error")]
    Internal(rootcause::Report),
}

impl From<rootcause::Report> for WorkLogError {
    fn from(report: rootcause::Report) -> Self {
        Self::Internal(report)
    }
}
