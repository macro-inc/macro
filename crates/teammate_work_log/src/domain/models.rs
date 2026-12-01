//! Work log rows and their rules.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The longest summary, in characters. The table checks the same bound.
pub const MAX_SUMMARY_CHARS: usize = 2000;

/// The most entities one row links.
pub const MAX_LINKS: usize = 20;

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
    /// Its kind.
    pub kind: WorkLogKind,
    /// What happened, in plain words.
    pub summary: String,
    /// Small facts per kind.
    pub detail: Option<serde_json::Value>,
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
    /// Its kind.
    pub kind: WorkLogKind,
    /// What happened.
    pub summary: String,
    /// Small facts per kind.
    pub detail: Option<serde_json::Value>,
    /// What it touched that the reader can see.
    pub links: Vec<EntityLink>,
    /// When it was written.
    pub occurred_at: DateTime<Utc>,
    /// The runtime minutes billed for its wake so far.
    pub wake_minutes: Option<u32>,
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
