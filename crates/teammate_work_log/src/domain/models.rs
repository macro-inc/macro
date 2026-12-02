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
    /// The teammate's month reached a spending limit; Macro wrote this.
    BudgetReached,
}

impl WorkLogKind {
    /// Whether the teammate's runtime may write rows of this kind: its notes,
    /// and the CAPTCHAs and sign-ins its code saw. The rest are Macro's.
    pub fn runtime_writes(self) -> bool {
        matches!(self, Self::Note | Self::Captcha | Self::SignIn)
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
    /// The teammate's month reached a spending limit, so new work waits.
    BudgetReached(LimitReached),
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

/// A spending limit the teammate's month reached, in US cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitReached {
    /// What the month cost when it was reached.
    pub spent_minor: i64,
    /// The limit.
    pub limit_minor: i64,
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
            Self::BudgetReached(_) => WorkLogKind::BudgetReached,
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
        Ok(match serde_json::to_value(self)? {
            serde_json::Value::Object(mut fields) => {
                fields.remove("detail").unwrap_or(serde_json::Value::Null)
            }
            other => other,
        })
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
    /// A linked entity, the task or the teammate is not visible to the caller.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The id belongs to another teammate's row.
    #[error("that id belongs to another row")]
    Conflict,
    /// Storage or another dependency failed.
    #[error("internal work log error")]
    Internal(rootcause::Report),
}

impl From<rootcause::Report> for WorkLogError {
    fn from(report: rootcause::Report) -> Self {
        Self::Internal(report)
    }
}
