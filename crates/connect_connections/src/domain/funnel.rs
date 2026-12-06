//! The connect funnel: each step a user's attempt to connect an app reaches,
//! from the connect session to the first tool call, so where people drop off
//! is something to read, not guess.
//!
//! An attempt is one connect session, named by a digest of its token. Its
//! steps, in order:
//!
//! - `started`: the customer created the connect session.
//! - `sent_to_vendor`: the user opened the connect link and Connect sent them
//!   to the vendor's authorize page. The vendor's page itself is out of sight:
//!   reaching it and being sent there are the same thing here.
//! - `returned`: the vendor sent the user back; `detail` is the vendor's
//!   error (Slack's `access_denied`) or why the return was refused
//!   (`expired_state`), and empty when it came back with a code.
//! - `installed`: the grant is stored; `workspace_id` is the vendor's
//!   workspace when it names one (Slack's team id).
//! - `failed`: the attempt ended without a grant; `detail` says why.
//! - `first_tool_call`: the first tool call on the connection that attempt
//!   installed; `detail` is the tool, with ` failed` when the call failed.
//!
//! An attempt that stopped has no later step: its last step is where it
//! stopped. Recording never fails or slows a connect or a tool call.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, Utc};
use connect_core::domain::Error;
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

/// A step of the funnel, in the order an attempt reaches them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunnelStep {
    /// The customer created the connect session.
    Started,
    /// Connect sent the user to the vendor's consent.
    SentToVendor,
    /// The vendor's callback came back, with a code or an error.
    Returned,
    /// The grant was stored: the connection exists.
    Installed,
    /// The connect ended in a failure, with why as the detail.
    Failed,
    /// The connection's first tool call, with the tool as the detail.
    FirstToolCall,
}

impl FunnelStep {
    /// Every step, in funnel order.
    pub const ALL: [Self; 6] = [
        Self::Started,
        Self::SentToVendor,
        Self::Returned,
        Self::Installed,
        Self::Failed,
        Self::FirstToolCall,
    ];

    /// The step as stored and reported.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::SentToVendor => "sent_to_vendor",
            Self::Returned => "returned",
            Self::Installed => "installed",
            Self::Failed => "failed",
            Self::FirstToolCall => "first_tool_call",
        }
    }
}

/// One step one attempt reached, to record.
pub struct FunnelEvent<'a> {
    /// The attempt: [`attempt_id`] of its session's token.
    pub attempt: &'a str,
    /// The customer that started it.
    pub customer_id: Uuid,
    /// The customer's `external_user_id` for the user.
    pub user_id: &'a str,
    /// The app being connected.
    pub app_id: &'a str,
    /// The step reached.
    pub step: FunnelStep,
    /// What the step says more: an error, a reason, a tool.
    pub detail: Option<&'a str>,
    /// The vendor's workspace, once an install names one.
    pub workspace_id: Option<&'a str>,
    /// The connection, once there is one.
    pub connection_id: Option<Uuid>,
}

/// The attempt a connect session is: a digest of its token, which is a
/// bearer link and is never stored here.
pub fn attempt_id(session_token: &str) -> String {
    Sha256::digest(format!("funnel\0{session_token}").as_bytes())[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One recorded step, as stored, with whether its attempt's connection is
/// still there and active now.
#[derive(Clone, Debug)]
pub struct FunnelRow {
    /// The attempt: [`attempt_id`] of its session's token.
    pub attempt: String,
    /// The customer that started it.
    pub customer_id: Uuid,
    /// The customer's id for the user.
    pub external_user_id: String,
    /// The step, as [`FunnelStep::as_str`] spells it.
    pub step: String,
    /// What the step says more: an error, a reason, a tool.
    pub detail: Option<String>,
    /// The vendor's workspace, once an install named one.
    pub workspace_id: Option<String>,
    /// The connection, once there was one.
    pub connection_id: Option<Uuid>,
    /// When the step was reached.
    pub at: DateTime<Utc>,
    /// The attempt's connection still exists and is active.
    pub connected_now: bool,
}

/// The funnel for one app over a window: how many attempts reached each
/// step, and each attempt's steps.
#[expect(
    missing_docs,
    reason = "a doc comment on a ToSchema type becomes a schema description, and /openapi.json stays byte for byte"
)]
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct FunnelReport {
    pub app_id: String,
    /// Attempts that started at or after this.
    pub from: DateTime<Utc>,
    /// And before this.
    pub to: DateTime<Utc>,
    /// Every step, in funnel order.
    pub steps: Vec<StepCount>,
    /// Newest first.
    pub attempts: Vec<FunnelAttempt>,
}

#[expect(
    missing_docs,
    reason = "a doc comment on a ToSchema type becomes a schema description, and /openapi.json stays byte for byte"
)]
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct StepCount {
    pub step: String,
    /// Attempts that reached it.
    pub attempts: usize,
    /// Distinct workspaces among them, for attempts whose workspace is known.
    pub workspaces: usize,
    /// How many of them had each `detail`: an error, a reason, a tool.
    pub details: BTreeMap<String, usize>,
}

#[expect(
    missing_docs,
    reason = "a doc comment on a ToSchema type becomes a schema description, and /openapi.json stays byte for byte"
)]
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct FunnelAttempt {
    pub attempt: String,
    pub customer_id: Uuid,
    pub external_user_id: String,
    /// The vendor's workspace, once the install named one.
    pub workspace_id: Option<String>,
    pub connection_id: Option<Uuid>,
    /// Its connection still exists and is active: still installed.
    pub connected_now: bool,
    pub started_at: DateTime<Utc>,
    /// Its latest step: where it stopped, if it stopped.
    pub last_step: String,
    /// Oldest first.
    pub steps: Vec<AttemptStep>,
}

#[expect(
    missing_docs,
    reason = "a doc comment on a ToSchema type becomes a schema description, and /openapi.json stays byte for byte"
)]
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AttemptStep {
    pub step: String,
    pub at: DateTime<Utc>,
    pub detail: Option<String>,
}

/// The app a funnel read covers when none is asked for.
pub const DEFAULT_APP: &str = "slack";
/// The window when none is asked for: the last 30 days.
pub const DEFAULT_WINDOW: Duration = Duration::days(30);
/// The longest window one read covers.
pub const MAX_WINDOW: Duration = Duration::days(366);

/// A read's window from its bounds: `to` defaults to `now`, `from` to
/// [`DEFAULT_WINDOW`] before `to`. `invalid_window` unless `from` is before
/// `to` and they are at most [`MAX_WINDOW`] apart.
pub fn window(
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Result<(DateTime<Utc>, DateTime<Utc>), Error> {
    let to = to.unwrap_or(now);
    let from = from.unwrap_or(to - DEFAULT_WINDOW);
    if from >= to || to - from > MAX_WINDOW {
        return Err(Error::InvalidRequest("invalid_window"));
    }
    Ok((from, to))
}

/// Rows of whole attempts, in the order they were recorded, into the report.
pub fn report(
    app_id: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    rows: Vec<FunnelRow>,
) -> FunnelReport {
    let mut by_attempt: BTreeMap<String, Vec<FunnelRow>> = BTreeMap::new();
    for row in rows {
        by_attempt.entry(row.attempt.clone()).or_default().push(row);
    }
    let mut attempts: Vec<FunnelAttempt> = by_attempt
        .into_iter()
        .filter_map(|(attempt, mut rows)| {
            // Stable: rows recorded in one instant keep the order they came in.
            rows.sort_by_key(|row| row.at);
            let first = rows.first()?;
            let started_at = first.at;
            let customer_id = first.customer_id;
            let external_user_id = first.external_user_id.clone();
            let workspace_id = rows.iter().rev().find_map(|row| row.workspace_id.clone());
            let connection_id = rows.iter().rev().find_map(|row| row.connection_id);
            let connected_now = rows.iter().any(|row| row.connected_now);
            let last_step = rows.last()?.step.clone();
            Some(FunnelAttempt {
                attempt,
                customer_id,
                external_user_id,
                workspace_id,
                connection_id,
                connected_now,
                started_at,
                last_step,
                steps: rows
                    .into_iter()
                    .map(|row| AttemptStep {
                        step: row.step,
                        at: row.at,
                        detail: row.detail,
                    })
                    .collect(),
            })
        })
        .collect();
    attempts.sort_by_key(|attempt| std::cmp::Reverse(attempt.started_at));
    let steps = FunnelStep::ALL
        .into_iter()
        .map(|step| {
            let name = step.as_str();
            let reached: Vec<&FunnelAttempt> = attempts
                .iter()
                .filter(|attempt| attempt.steps.iter().any(|s| s.step == name))
                .collect();
            let workspaces: BTreeSet<&str> = reached
                .iter()
                .filter_map(|attempt| attempt.workspace_id.as_deref())
                .collect();
            let mut details = BTreeMap::new();
            for attempt in &reached {
                let seen: BTreeSet<&str> = attempt
                    .steps
                    .iter()
                    .filter(|s| s.step == name)
                    .filter_map(|s| s.detail.as_deref())
                    .collect();
                for detail in seen {
                    *details.entry(detail.to_owned()).or_insert(0) += 1;
                }
            }
            StepCount {
                step: name.to_owned(),
                attempts: reached.len(),
                workspaces: workspaces.len(),
                details,
            }
        })
        .collect();
    FunnelReport {
        app_id: app_id.to_owned(),
        from,
        to,
        steps,
        attempts,
    }
}

#[cfg(test)]
mod test;
