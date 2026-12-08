use std::io::{self, BufRead, Write};
use std::num::NonZeroUsize;

use clap::Parser;
use macro_env::Environment;

use crate::operator_inbound::{Deployment, write_json};

use crate::core::{Report, Selection};

#[cfg(test)]
mod test;

#[derive(Debug, Parser)]
#[command(name = super::COMMAND, version, about = "Backfill task duplicate embeddings")]
pub(super) struct Cli {
    /// Deployment to target.
    #[arg(long, value_enum)]
    pub(super) env: Deployment,

    /// Write embeddings. By default, preview the number of tasks.
    #[arg(long, conflicts_with = "dry_run")]
    execute: bool,

    /// Explicitly request the default preview behavior.
    #[arg(long)]
    dry_run: bool,

    /// Approve a write without prompting. Requires --execute.
    #[arg(long, requires = "execute")]
    pub(super) yes: bool,

    /// Include tasks with existing embeddings.
    #[arg(long)]
    force: bool,

    /// Clear all stored embeddings instead of backfilling.
    #[arg(long, requires = "execute", conflicts_with_all = ["force", "limit"])]
    clear: bool,

    /// Cap the number of tasks selected.
    #[arg(long, value_parser = clap::value_parser!(i64).range(0..))]
    limit: Option<i64>,

    /// Number of tasks to embed and write concurrently.
    #[arg(long, default_value = "8")]
    pub(super) concurrency: NonZeroUsize,

    /// Write the result as one JSON document.
    #[arg(long)]
    pub(super) json: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Mode {
    DryRun,
    Execute,
    Clear,
}

impl Mode {
    pub(super) fn action(&self) -> Option<&'static str> {
        match self {
            Self::DryRun => None,
            Self::Execute => Some("backfill task embeddings"),
            Self::Clear => Some("clear all task embeddings"),
        }
    }
}

impl Cli {
    pub(super) fn mode(&self) -> Mode {
        match (self.execute, self.clear) {
            (false, _) => Mode::DryRun,
            (true, false) => Mode::Execute,
            (true, true) => Mode::Clear,
        }
    }

    pub(super) fn selection(&self) -> Selection {
        Selection {
            force: self.force,
            limit: self.limit,
        }
    }
}

pub(super) fn write_report(mut output: impl Write, json: bool, report: &Report) -> io::Result<()> {
    if json {
        return write_json(output, report);
    }
    match report {
        Report::DryRun { selected } => writeln!(output, "Would embed {selected} task(s)"),
        Report::Execute {
            selected,
            succeeded,
            failed,
        } => writeln!(
            output,
            "Processed {selected} task(s). Succeeded: {succeeded}. Failed: {failed}."
        ),
        Report::Clear => writeln!(output, "Cleared all task embeddings"),
    }
}

/// Reject non-interactive writes unless the operator passed `--yes`.
pub(super) fn can_confirm(yes: bool, stdin_is_tty: bool, stderr_is_tty: bool) -> bool {
    yes || (stdin_is_tty && stderr_is_tty)
}

/// Send the resolved write target and action to stderr and require a full reply line.
pub(super) fn confirm(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    host: &str,
    database: &str,
    action: &str,
) -> bool {
    let answer = format!("{environment} {action}");
    let prompt = writeln!(
        diagnostics,
        "{action} on {environment} PostgreSQL {host}/{database}.\nType '{answer}' to continue:"
    )
    .and_then(|()| diagnostics.flush());

    let mut reply = String::new();
    prompt.is_ok()
        && input.read_line(&mut reply).is_ok_and(|read| read > 0)
        && reply.ends_with('\n')
        && reply.trim_end_matches(['\r', '\n']) == answer
}
