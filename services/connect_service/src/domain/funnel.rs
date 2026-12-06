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

use chrono::{DateTime, Utc};
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

/// A step of the funnel, in the order an attempt reaches them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunnelStep {
    Started,
    SentToVendor,
    Returned,
    Installed,
    Failed,
    FirstToolCall,
}

impl FunnelStep {
    pub const ALL: [Self; 6] = [
        Self::Started,
        Self::SentToVendor,
        Self::Returned,
        Self::Installed,
        Self::Failed,
        Self::FirstToolCall,
    ];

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
    pub attempt: &'a str,
    pub customer_id: Uuid,
    pub user_id: &'a str,
    pub app_id: &'a str,
    pub step: FunnelStep,
    pub detail: Option<&'a str>,
    pub workspace_id: Option<&'a str>,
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
    pub attempt: String,
    pub customer_id: Uuid,
    pub external_user_id: String,
    pub step: String,
    pub detail: Option<String>,
    pub workspace_id: Option<String>,
    pub connection_id: Option<Uuid>,
    pub at: DateTime<Utc>,
    pub connected_now: bool,
}

/// The funnel for one app over a window: how many attempts reached each
/// step, and each attempt's steps.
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

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AttemptStep {
    pub step: String,
    pub at: DateTime<Utc>,
    pub detail: Option<String>,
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
mod test {
    use chrono::TimeZone as _;

    use super::*;

    fn row(attempt: &str, step: &str, minute: u32, detail: Option<&str>) -> FunnelRow {
        FunnelRow {
            attempt: attempt.into(),
            customer_id: Uuid::nil(),
            external_user_id: format!("user-{attempt}"),
            step: step.into(),
            detail: detail.map(str::to_owned),
            workspace_id: (step == "installed" || step == "first_tool_call")
                .then(|| format!("T-{attempt}")),
            connection_id: None,
            at: Utc.with_ymd_and_hms(2026, 12, 1, 7, minute, 0).unwrap(),
            connected_now: false,
        }
    }

    #[test]
    fn attempts_are_a_digest_of_the_token_and_never_the_token() {
        let id = attempt_id("secret-token");
        assert_eq!(id.len(), 16);
        assert_eq!(id, attempt_id("secret-token"));
        assert_ne!(id, attempt_id("other-token"));
        assert!(!id.contains("secret"));
    }

    #[test]
    fn the_report_counts_each_step_once_per_attempt_and_says_where_each_stopped() {
        let rows = vec![
            row("a", "started", 0, None),
            row("a", "sent_to_vendor", 1, None),
            row("a", "sent_to_vendor", 2, None),
            row("a", "returned", 3, None),
            row("a", "installed", 3, None),
            row("a", "first_tool_call", 5, Some("search_messages")),
            row("b", "started", 10, None),
            row("b", "sent_to_vendor", 11, None),
            row("b", "returned", 12, Some("access_denied")),
            row("b", "failed", 12, Some("access_denied")),
            row("c", "started", 20, None),
            row("c", "sent_to_vendor", 21, None),
        ];
        let from = Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap();
        let report = report("slack", from, from + chrono::Duration::days(1), rows);
        let counts: Vec<(&str, usize, usize)> = report
            .steps
            .iter()
            .map(|step| (step.step.as_str(), step.attempts, step.workspaces))
            .collect();
        assert_eq!(
            counts,
            [
                ("started", 3, 1),
                ("sent_to_vendor", 3, 1),
                ("returned", 2, 1),
                ("installed", 1, 1),
                ("failed", 1, 0),
                ("first_tool_call", 1, 1),
            ]
        );
        assert_eq!(report.steps[2].details["access_denied"], 1);
        let stopped: Vec<(&str, &str)> = report
            .attempts
            .iter()
            .map(|attempt| (attempt.attempt.as_str(), attempt.last_step.as_str()))
            .collect();
        assert_eq!(
            stopped,
            [
                ("c", "sent_to_vendor"),
                ("b", "failed"),
                ("a", "first_tool_call")
            ]
        );
        assert_eq!(report.attempts[2].workspace_id.as_deref(), Some("T-a"));
    }
}
