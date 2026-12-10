#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use rootcause::{Report, report};
use thiserror::Error;
use uuid::Uuid;

use crate::core::{
    BackfillMode, BackfillReport, Concurrency, LinkSelection, Outcome, parse_concurrency,
};

/// Operator CLI for recomputing Outlook `email_messages.snippet` from stored reply bodies.
#[derive(Debug, Parser)]
#[command(
    name = "backfill_outlook_snippets",
    about = "Recompute Outlook email_messages.snippet from stored reply bodies"
)]
pub(crate) struct Cli {
    /// Target environment whose database will be used.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Outlook link UUID(s) to backfill (repeatable or comma-separated).
    /// Conflicts with --all-links. Falls back to LINK_IDS when neither flag is passed.
    #[arg(
        long = "link-id",
        value_name = "UUID",
        value_delimiter = ',',
        value_parser = parse_link_id,
        conflicts_with = "all_links"
    )]
    pub(crate) link_ids: Vec<Uuid>,

    /// Process every Outlook link.
    /// Conflicts with --link-id. Required with --execute when --link-id is omitted.
    #[arg(long = "all-links", conflicts_with = "link_ids")]
    pub(crate) all_links: bool,

    /// Number of links processed concurrently (1..=50; default 1, falls back to CONCURRENCY).
    #[arg(long, value_name = "1..=50", value_parser = parse_concurrency)]
    pub(crate) concurrency: Option<Concurrency>,

    /// Rewrite stale snippets in PostgreSQL. By default, runs in read-only dry-run mode.
    #[arg(long)]
    pub(crate) execute: bool,

    /// Exit with status 1 if a dry-run scan finds any stale snippets (conflicts with --execute).
    #[arg(long = "fail-on-stale", conflicts_with = "execute")]
    pub(crate) fail_on_stale: bool,

    /// Skip the interactive confirmation prompt on stderr (requires --execute).
    #[arg(long, requires = "execute")]
    pub(crate) yes: bool,

    /// Print the summary report as a single JSON document followed by a newline.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn mode(&self) -> BackfillMode {
        if self.execute {
            BackfillMode::Execute
        } else {
            BackfillMode::DryRun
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

/// Request interactive confirmation on stderr before rewriting Outlook snippets.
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
        "Backfill Outlook snippets (rewrite stale email_messages.snippet) for {scope} (concurrency {concurrency}) against {database} in {environment}? Type 'yes' to confirm: "
    )?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the snippet backfill report to stdout as a single JSON line or human-readable text.
pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &BackfillReport,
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
        BackfillMode::DryRun => "dry-run",
        BackfillMode::Execute => "execute",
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
    writeln!(output, "Succeeded links: {}", report.succeeded_links)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Failed links: {}", report.failed_links)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Pages scanned: {}", report.total_pages)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Messages scanned: {}",
        report.total_messages_scanned
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Stale snippets: {}", report.total_stale_snippets)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Updated snippets: {}",
        report.total_updated_snippets
    )
    .map_err(|err| report!("failed to write report: {err}"))?;

    if !report.results.is_empty() {
        writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
        writeln!(output, "Results").map_err(|err| report!("failed to write report: {err}"))?;
        for item in &report.results {
            write!(
                output,
                "{}  status={}  pages={}  messages={}  stale={}  updated={}",
                item.link_id,
                item.status,
                item.pages,
                item.messages_scanned,
                item.stale_snippets,
                item.updated_snippets
            )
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
            Outcome::PartialFailure | Outcome::OperationalFailure | Outcome::StaleSnippetsFound => {
                Self::FAILURE
            }
            Outcome::Refused => Self::from(3),
        }
    }
}
