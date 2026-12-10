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

/// Operator CLI for verifying and backfilling `email_threads.is_signal`.
#[derive(Debug, Parser)]
#[command(
    name = "backfill_signal_flags",
    about = "Verify or backfill the denormalized email_threads.is_signal column"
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

    /// Number of users processed concurrently (1..=50; default 1, falls back to CONCURRENCY).
    #[arg(long, value_name = "1..=50", value_parser = parse_concurrency)]
    pub(crate) concurrency: Option<Concurrency>,

    /// Update `email_threads.is_signal` in PostgreSQL. By default, runs in read-only verify mode.
    #[arg(long)]
    pub(crate) execute: bool,

    /// Clear stale true flags and recompute every thread per link in one transaction (requires --execute).
    #[arg(long = "full-recompute", requires = "execute")]
    pub(crate) full_recompute: bool,

    /// Exit with status 1 if a dry-run verify scan finds any mismatched threads (conflicts with --execute).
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
        if !self.execute {
            BackfillMode::Verify
        } else if self.full_recompute {
            BackfillMode::FullRecompute
        } else {
            BackfillMode::SetTrueOnly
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

/// Request interactive confirmation on stderr before updating `email_threads.is_signal`.
///
/// Displays only sanitized target details, write mode, concurrency, and user count
/// (never raw macro IDs, email addresses, or database credentials).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    database: &str,
    mode: BackfillMode,
    selection: &UserSelection,
    concurrency: Concurrency,
) -> io::Result<bool> {
    let scope = selection.confirmation_scope();
    let action = match mode {
        BackfillMode::SetTrueOnly => "set-true-only: set email_threads.is_signal = true",
        BackfillMode::FullRecompute => {
            "full-recompute: clear and recompute email_threads.is_signal"
        }
        BackfillMode::Verify => "verify: read-only check of email_threads.is_signal",
    };

    write!(
        diagnostics,
        "Backfill signal flags ({action}) for {scope} (concurrency {concurrency}) against {database} in {environment}? Type 'yes' to confirm: "
    )?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the signal-flag backfill report to stdout as a single JSON line or human-readable text.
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

    writeln!(output, "Environment: {}", report.environment)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Mode: {}", report.mode.label())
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
    writeln!(
        output,
        "Users without links: {}",
        report.users_without_links
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Failed users: {}", report.failed_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Links processed: {}", report.total_links)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Mismatched threads: {}",
        report.total_mismatched_threads
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Cleared threads: {}", report.total_cleared_threads)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Flagged threads: {}", report.total_flagged_threads)
        .map_err(|err| report!("failed to write report: {err}"))?;

    if !report.results.is_empty() {
        writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
        writeln!(output, "Results").map_err(|err| report!("failed to write report: {err}"))?;
        for item in &report.results {
            write!(
                output,
                "{}  status={}  links={}  mismatched={}  cleared={}  flagged={}",
                item.macro_id,
                item.status.label(),
                item.links_processed,
                item.mismatched_threads,
                item.cleared_threads,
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
            Outcome::PartialFailure | Outcome::OperationalFailure | Outcome::DiscrepanciesFound => {
                Self::FAILURE
            }
            Outcome::Refused => Self::from(3),
        }
    }
}
