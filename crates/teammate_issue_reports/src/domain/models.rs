//! Reports and their rules.

use chrono::{DateTime, Duration, Utc};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The longest summary, in characters.
pub const MAX_SUMMARY_CHARS: usize = 300;

/// The longest "what I was doing" and "what I tried", in characters.
pub const MAX_STORY_CHARS: usize = 1000;

/// The longest capability name or runtime version, in characters.
pub const MAX_NAME_CHARS: usize = 80;

/// How long reports of one problem keep going to the same thread.
pub const DEDUPE_WINDOW: Duration = Duration::hours(24);

/// The window the rate limits count new threads in.
pub const RATE_WINDOW: Duration = Duration::hours(1);

/// The most new threads one teammate opens in [`RATE_WINDOW`].
pub const MAX_THREADS_PER_TEAMMATE: u32 = 5;

/// The most new threads all teammates open in [`RATE_WINDOW`].
pub const MAX_THREADS_OVERALL: u32 = 60;

/// What went wrong, as the teammate saw it.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::IntoStaticStr,
    strum::EnumIter,
)]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "teammate_issue_category", rename_all = "snake_case")
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum IssueCategory {
    /// A Macro service answered with an error (a 5xx, a refusal that makes
    /// no sense, a timeout).
    MacroServiceError,
    /// Macro answered, but with empty or garbled data (an email with no body).
    EmptyOrGarbledData,
    /// The teammate needs something Macro gives it no way to do.
    MissingCapability,
    /// Macro refused the teammate something its job needs.
    PermissionDenied,
    /// A site outside Macro blocked the teammate (a CAPTCHA it could not
    /// pass, a ban). Not Macro's fault, so it is reported at a lower priority.
    ExternalSiteBlocked,
}

impl IssueCategory {
    /// What engineers read.
    pub fn label(self) -> &'static str {
        match self {
            Self::MacroServiceError => "Macro service error",
            Self::EmptyOrGarbledData => "Empty or garbled data",
            Self::MissingCapability => "Missing capability",
            Self::PermissionDenied => "Permission denied",
            Self::ExternalSiteBlocked => "External site blocked",
        }
    }

    /// Whether Macro itself is at fault, rather than a site outside it.
    pub fn is_macro(self) -> bool {
        !matches!(self, Self::ExternalSiteBlocked)
    }
}

/// An OpenTelemetry trace id: 32 lowercase hex digits, not all zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceId(String);

impl TraceId {
    /// Parse a trace id, refusing anything that isn't one.
    pub fn parse(value: &str) -> Result<Self, IssueReportError> {
        let value = value.trim().to_ascii_lowercase();
        let hex = value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !hex || value.bytes().all(|byte| byte == b'0') {
            return Err(IssueReportError::InvalidInput(
                "traceId is a trace's 32 hex digits".to_string(),
            ));
        }
        Ok(Self(value))
    }

    /// The id's text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What a teammate's runtime reports, as it sent it.
#[derive(Debug, Clone)]
pub struct IssueReport {
    /// The runtime's id for this report (UUIDv7), so a retry is one report.
    pub id: Uuid,
    /// The teammate's account.
    pub agent: MacroUserIdStr<'static>,
    /// The teammate's name.
    pub agent_name: String,
    /// The teammate's team.
    pub team_id: Uuid,
    /// What went wrong.
    pub category: IssueCategory,
    /// The capability or function that failed (`mailbox.readMessage`).
    pub capability: Option<String>,
    /// One line on what is broken.
    pub summary: String,
    /// What the teammate was doing when it broke.
    pub what_i_was_doing: String,
    /// What it tried before giving up.
    pub what_i_tried: String,
    /// The trace that shows it.
    pub trace_id: Option<TraceId>,
    /// The wake it happened in, when known.
    pub wake_id: Option<Uuid>,
    /// The teammate runtime's version.
    pub runtime_version: Option<String>,
    /// Where it happened.
    pub environment: Environment,
}

impl IssueReport {
    /// The report with its text trimmed, bounded and masked of secrets, or
    /// why it can't be filed.
    pub fn validated(self) -> Result<Self, IssueReportError> {
        if self.id.get_version_num() != 7 {
            return Err(IssueReportError::InvalidInput(
                "id is a UUIDv7".to_string(),
            ));
        }
        let summary = bounded("summary", &self.summary, MAX_SUMMARY_CHARS)?;
        let what_i_was_doing =
            bounded("whatIWasDoing", &self.what_i_was_doing, MAX_STORY_CHARS)?;
        let what_i_tried = bounded("whatITried", &self.what_i_tried, MAX_STORY_CHARS)?;
        let capability = self
            .capability
            .as_deref()
            .map(|capability| name("capability", capability))
            .transpose()?;
        let runtime_version = self
            .runtime_version
            .as_deref()
            .map(|version| name("runtimeVersion", version))
            .transpose()?;
        Ok(Self {
            summary,
            what_i_was_doing,
            what_i_tried,
            capability,
            runtime_version,
            ..self
        })
    }

    /// The problem this report is about: one teammate, one category, one
    /// capability. Reports of it within [`DEDUPE_WINDOW`] share a thread.
    pub fn fingerprint(&self) -> Uuid {
        let category: &'static str = self.category.into();
        let key = format!(
            "{}\n{category}\n{}",
            self.agent.as_ref(),
            self.capability.as_deref().unwrap_or_default()
        );
        Uuid::new_v5(&FINGERPRINT_NAMESPACE, key.as_bytes())
    }
}

/// The namespace fingerprints are derived in.
const FINGERPRINT_NAMESPACE: Uuid = Uuid::from_u128(0x7e3a_15e0_0000_4000_8000_7e3a_15e0_0000);

/// `text` trimmed, at most `max` characters, with its secrets masked.
fn bounded(field: &str, text: &str, max: usize) -> Result<String, IssueReportError> {
    let text = text.trim();
    let chars = text.chars().count();
    if chars == 0 || chars > max {
        return Err(IssueReportError::InvalidInput(format!(
            "{field} is 1 to {max} characters"
        )));
    }
    Ok(secret_masking::mask(text).text.into_owned())
}

/// A short name (a capability, a version): letters, digits and `._:/@+-`.
fn name(field: &str, value: &str) -> Result<String, IssueReportError> {
    let value = value.trim();
    let allowed = value
        .chars()
        .all(|char| char.is_ascii_alphanumeric() || "._:/@+-".contains(char));
    if value.is_empty() || value.chars().count() > MAX_NAME_CHARS || !allowed {
        return Err(IssueReportError::InvalidInput(format!(
            "{field} is 1 to {MAX_NAME_CHARS} letters, digits and ._:/@+-"
        )));
    }
    Ok(value.to_string())
}

/// The facts storage keeps about a report: never its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filed {
    /// The report's id.
    pub id: Uuid,
    /// The problem it is about.
    pub fingerprint: Uuid,
    /// The teammate.
    pub agent: MacroUserIdStr<'static>,
    /// Its team.
    pub team_id: Uuid,
    /// What went wrong.
    pub category: IssueCategory,
    /// When it came in.
    pub at: DateTime<Utc>,
}

/// What storage made of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filing {
    /// The report is in a thread: a new one when it is the first report of
    /// its problem in [`DEDUPE_WINDOW`] (the thread's id is then the
    /// report's), else the problem's open one.
    Thread {
        /// The thread's id: its first report's.
        thread: Uuid,
        /// Reports in the thread, this one included.
        reports: u32,
        /// Whether the thread's root message was posted.
        posted: bool,
        /// Whether storage already had this report: a retry, which counted
        /// nothing again.
        replayed: bool,
    },
    /// A new thread over a rate limit: nothing stored.
    RateLimited,
}

/// What came of a report, for the teammate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum ReportOutcome {
    /// Posted to the engineers as a new thread.
    Posted,
    /// The engineers already have this problem in a thread; the report was
    /// counted there.
    Repeated {
        /// Reports in the thread, this one included.
        reports: u32,
    },
    /// Recorded, but this environment has no channel to post it to.
    Recorded,
    /// Too many reports lately; nothing was posted. Try again in an hour if
    /// it still matters.
    RateLimited,
}

/// Why a report was not filed.
#[derive(Debug, thiserror::Error)]
pub enum IssueReportError {
    /// The report breaks a rule; the message says which.
    #[error("{0}")]
    InvalidInput(String),
    /// Storage or the channel failed.
    #[error("internal error")]
    Internal(rootcause::Report),
}
