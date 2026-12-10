#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use thiserror::Error;

use crate::core::{
    BackfillMode, BackfillReport, Concurrency, Outcome, UserSelection, parse_concurrency,
};

/// Operator CLI for backfilling `email_threads.has_calendar_attachment`.
#[derive(Debug, Parser)]
#[command(
    name = "backfill_calendar_flags",
    about = "Backfill email_threads.has_calendar_attachment for threads with iCalendar attachments"
)]
pub(crate) struct Cli {
    /// Target environment whose database will be used.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Macro user ID(s) to backfill (repeatable or comma-separated).
    /// Conflicts with --all-users. Falls back to MACRO_IDS when neither flag is passed.
    #[arg(
        long = "macro-id",
        value_name = "MACRO_USER_ID",
        value_delimiter = ',',
        value_parser = parse_macro_user_id,
        conflicts_with = "all_users"
    )]
    pub(crate) macro_ids: Vec<MacroUserIdStr<'static>>,

    /// Process every user with an email link.
    /// Conflicts with --macro-id. Required with --execute when --macro-id is omitted.
    #[arg(long = "all-users", conflicts_with = "macro_ids")]
    pub(crate) all_users: bool,

    /// Number of users processed concurrently (1..=50; default 10, falls back to CONCURRENCY).
    #[arg(long, value_name = "1..=50", value_parser = parse_concurrency)]
    pub(crate) concurrency: Option<Concurrency>,

    /// Set email_threads.has_calendar_attachment = true in PostgreSQL.
    /// By default, runs in read-only dry-run mode.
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

/// Argument parsing error for `--macro-id`.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum MacroIdArgError {
    #[error("macro user ID must not be empty")]
    Empty,
    #[error("invalid macro user ID (expected format: macro|<email>)")]
    InvalidFormat,
}

pub(crate) fn parse_macro_user_id(raw: &str) -> Result<MacroUserIdStr<'static>, MacroIdArgError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(MacroIdArgError::Empty);
    }

    MacroUserIdStr::try_from(trimmed.to_owned()).map_err(|_| MacroIdArgError::InvalidFormat)
}

/// Request interactive confirmation on stderr before updating calendar flags.
///
/// Displays only sanitized target details and counts (never raw macro IDs, emails, or credentials).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    database: &str,
    selection: &UserSelection,
    concurrency: Concurrency,
) -> io::Result<bool> {
    let scope = selection.confirmation_scope();
    write!(
        diagnostics,
        "Backfill calendar flags (set email_threads.has_calendar_attachment = true) for {scope} (concurrency {concurrency}) against {database} in {environment}? Type 'yes' to confirm: "
    )?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the calendar flag backfill report to stdout as a single JSON line or human-readable text.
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
    writeln!(output, "Total users: {}", report.total_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Succeeded users: {}", report.succeeded_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Users without links: {}", report.no_link_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Failed users: {}", report.failed_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Links processed: {}", report.total_links)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Unflagged threads: {}",
        report.total_unflagged_threads
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Flagged threads: {}", report.total_flagged_threads)
        .map_err(|err| report!("failed to write report: {err}"))?;

    if !report.results.is_empty() {
        writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
        writeln!(output, "Results").map_err(|err| report!("failed to write report: {err}"))?;
        for item in &report.results {
            write!(
                output,
                "{}  status={}  links={}/{}  unflagged={}  flagged={}",
                item.macro_id,
                item.status.as_str(),
                item.links_processed,
                item.links_found,
                item.unflagged_threads,
                item.flagged_threads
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
            Outcome::PartialFailure | Outcome::OperationalFailure => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}
