//! Who ran an admin command, and the append-only record of it.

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
        /// Why the operator ran it, as they wrote it; required of
        /// destructive commands. Free text: kept in the audit row only.
        reason: Option<String>,
    },
    /// How a command ended: `ok` or the `AdminError` kind.
    Finished {
        /// The command's id.
        command_id: Uuid,
        /// How it ended.
        outcome: &'static str,
    },
}
