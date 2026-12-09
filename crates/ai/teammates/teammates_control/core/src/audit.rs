//! Who ran an admin command, and the append-only record of it.

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Who sent a command: a GitHub Actions run, or an operator at a terminal.
/// Never a person's name or email: a run is found by its id, and an
/// operator by the time and the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    /// A workflow run, by its `GITHUB_RUN_ID`.
    GithubRun {
        /// The run's id.
        run_id: u64,
    },
    /// An operator's terminal.
    Operator,
}

impl Actor {
    /// Its kind, for spans and the audit row.
    pub fn kind(self) -> &'static str {
        match self {
            Self::GithubRun { .. } => "githubRun",
            Self::Operator => "operator",
        }
    }

    /// Its run id, when it is a run.
    pub fn run_id(self) -> Option<u64> {
        match self {
            Self::GithubRun { run_id } => Some(run_id),
            Self::Operator => None,
        }
    }
}

/// A command's `Requested` record, as read back: who sent it, why and
/// when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditedRequest {
    /// Who sent it.
    pub actor: Actor,
    /// Why, for the commands that say.
    pub reason: Option<String>,
    /// When it was recorded.
    pub at: DateTime<Utc>,
}

/// One append-only audit record. A command gets a `Requested` record before
/// it runs and a `Finished` record after; both share its `command_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditRecord {
    /// A command about to run.
    Requested {
        /// The command's id.
        command_id: Uuid,
        /// Who sent it.
        actor: Actor,
        /// Its area.
        area: &'static str,
        /// Its command within the area.
        command: &'static str,
        /// What it acts on.
        target: Option<String>,
        /// Why, for the commands that say.
        reason: Option<&'static str>,
        /// It only checked and answered what it would do.
        dry_run: bool,
    },
    /// How a command ended: `ok` or the `AdminError` kind.
    Finished {
        /// The command's id.
        command_id: Uuid,
        /// How it ended.
        outcome: &'static str,
    },
}
