#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use email_core::mailbox::reimport::ReimportMode;
use macro_env::Environment;
use rootcause::{Report, report};
use thiserror::Error;
use uuid::Uuid;

use crate::core::{Concurrency, LinkSelection, Outcome, ReimportReport, parse_concurrency};

/// Operator CLI for restarting Outlook folder delta rounds at the current reader revision.
#[derive(Debug, Parser)]
#[command(
    name = "reimport_outlook_folders",
    about = "Re-import Outlook folders whose delta round started at an older reader revision"
)]
pub(crate) struct Cli {
    /// Target environment whose database will be used.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Outlook link UUID(s) to visit, in order (repeatable or comma-separated).
    /// Conflicts with --all-links. Falls back to LINK_IDS when neither flag is passed.
    #[arg(
        long = "link-id",
        value_name = "UUID",
        value_delimiter = ',',
        value_parser = parse_link_id,
        conflicts_with = "all_links"
    )]
    pub(crate) link_ids: Vec<Uuid>,

    /// Visit every Outlook link, oldest connection first.
    /// Conflicts with --link-id. Falls back to ALL_LINKS when neither flag is passed.
    #[arg(long = "all-links", conflicts_with = "link_ids")]
    pub(crate) all_links: bool,

    /// Number of links re-importing concurrently (1..=10; default 1, falls back to CONCURRENCY).
    #[arg(long, value_name = "1..=10", value_parser = parse_concurrency)]
    pub(crate) concurrency: Option<Concurrency>,

    /// Restart due folder delta rounds. By default, runs in dry-run (verify) mode and writes nothing.
    #[arg(long)]
    pub(crate) execute: bool,

    /// Skip the interactive confirmation prompt on stderr (requires --execute).
    #[arg(long, requires = "execute")]
    pub(crate) yes: bool,

    /// Print the summary report as a single JSON document followed by a newline.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn mode(&self) -> ReimportMode {
        if self.execute {
            ReimportMode::Apply
        } else {
            ReimportMode::Verify
        }
    }

    pub(crate) fn needs_confirmation(&self) -> bool {
        self.execute && !self.yes
    }

    pub(crate) fn can_confirm(&self, stdin_is_terminal: bool, stderr_is_terminal: bool) -> bool {
        !self.needs_confirmation() || (stdin_is_terminal && stderr_is_terminal)
    }
}

/// Closed environment target choices accepted on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum TargetEnv {
    Local,
    Dev,
    Prod,
}

impl From<TargetEnv> for Environment {
    fn from(value: TargetEnv) -> Self {
        match value {
            TargetEnv::Local => Self::Local,
            TargetEnv::Dev => Self::Develop,
            TargetEnv::Prod => Self::Production,
        }
    }
}

/// Argument parsing error for `--link-id`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum LinkIdArgError {
    #[error("link ID must not be empty")]
    Empty,
    #[error("invalid link ID (expected UUID)")]
    InvalidUuid,
}

pub(crate) fn parse_link_id(raw: &str) -> Result<Uuid, LinkIdArgError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(LinkIdArgError::Empty);
    }

    Uuid::parse_str(trimmed).map_err(|_| LinkIdArgError::InvalidUuid)
}

/// Request interactive confirmation on stderr before restarting Outlook folder delta rounds.
///
/// Displays only sanitized target details and counts (never database credentials).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    database: &str,
    selection: &LinkSelection,
    concurrency: Concurrency,
) -> io::Result<bool> {
    let scope = selection.confirmation_scope();
    write!(
        diagnostics,
        "Re-import Outlook folders (restart due folder delta rounds) for {scope} (concurrency {concurrency}) against {database} in {environment}? Type 'yes' to confirm: "
    )?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the re-import report to stdout as a single JSON line or human-readable text.
pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &ReimportReport,
) -> Result<(), Report> {
    if json {
        serde_json::to_writer(&mut output, report)
            .map_err(|err| report!("failed to serialize JSON report: {err}"))?;
        writeln!(output).map_err(|err| report!("failed to write report newline: {err}"))?;
        output
            .flush()
            .map_err(|err| report!("failed to flush stdout: {err}"))?;
        return Ok(());
    }

    let mode_label = match report.mode {
        ReimportMode::Verify => "dry-run",
        ReimportMode::Apply => "execute",
    };

    writeln!(output, "Environment: {}", report.environment)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Mode: {mode_label}")
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Database: {}", report.database)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Concurrency: {}", report.concurrency)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Total links: {}", report.total_links)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Interrupted: {}", report.interrupted)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Failures: {}", report.failures.len())
        .map_err(|err| report!("failed to write report: {err}"))?;

    if !report.outcomes.is_empty() {
        writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
        writeln!(output, "Outcomes").map_err(|err| report!("failed to write report: {err}"))?;
        for (name, count) in &report.outcomes {
            writeln!(output, "{name}: {count}")
                .map_err(|err| report!("failed to write report: {err}"))?;
        }
    }

    if !report.results.is_empty() {
        writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
        writeln!(output, "Results").map_err(|err| report!("failed to write report: {err}"))?;
        for item in &report.results {
            write!(output, "{}  outcome={}", item.link_id, item.outcome)
                .map_err(|err| report!("failed to write report: {err}"))?;
            if let Some(error) = &item.error {
                write!(output, "  error={error}")
                    .map_err(|err| report!("failed to write report: {err}"))?;
            }
            writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
        }
    }

    output
        .flush()
        .map_err(|err| report!("failed to flush stdout: {err}"))?;
    Ok(())
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::PartialFailure | Outcome::OperationalFailure => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}
