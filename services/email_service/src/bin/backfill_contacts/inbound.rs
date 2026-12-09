#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use thiserror::Error;

use crate::core::{BackfillItemStatus, BackfillReport, Mode, Outcome};

/// Operator CLI for backfilling sent-email contacts into contacts_service.
#[derive(Debug, Parser)]
#[command(
    name = "backfill_contacts",
    about = "Backfill sent-email contacts for one or more Macro user IDs"
)]
pub(crate) struct Cli {
    /// Target environment whose database and contacts queue will be used.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Macro user ID(s) to backfill (repeatable or comma-separated).
    /// Falls back to the MACRO_IDS environment variable when omitted.
    #[arg(
        long = "macro-id",
        value_name = "MACRO_USER_ID",
        value_delimiter = ',',
        value_parser = parse_macro_user_id
    )]
    pub(crate) macro_ids: Vec<MacroUserIdStr<'static>>,

    /// Optional contacts SQS queue name or URL override (validated against --env).
    #[arg(long = "contacts-queue", value_name = "QUEUE")]
    pub(crate) contacts_queue: Option<String>,

    /// Publish discovered contacts to SQS. By default, preview only (dry run).
    #[arg(long)]
    pub(crate) execute: bool,

    /// Approve publishing without an interactive prompt (requires --execute).
    #[arg(long, requires = "execute")]
    pub(crate) yes: bool,

    /// Print the report as a single JSON document followed by a newline.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn mode(&self) -> Mode {
        if self.execute {
            Mode::Execute
        } else {
            Mode::DryRun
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

/// Request interactive confirmation on stderr before publishing contacts to SQS.
///
/// Displays only sanitized target details and counts (never user emails or credentials).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    database: &str,
    contacts_queue: &str,
    macro_id_count: usize,
) -> io::Result<bool> {
    let noun = if macro_id_count == 1 {
        "macro ID"
    } else {
        "macro IDs"
    };
    write!(
        diagnostics,
        "Backfill contacts (publish to queue {contacts_queue}) for {macro_id_count} {noun} from {database} in {environment}? Type 'yes' to confirm: "
    )?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the backfill report to stdout as a single JSON line or human-readable text.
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
        Mode::DryRun => "dry-run",
        Mode::Execute => "execute",
    };

    writeln!(output, "Environment: {}", report.environment)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Mode: {mode_label}")
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Database: {}", report.database)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Contacts queue: {}", report.contacts_queue)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Requested macro IDs: {}", report.total_requested)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Succeeded: {}", report.succeeded)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Missing links: {}", report.missing_links)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Failed: {}", report.failed)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Contacts discovered: {}",
        report.contacts_discovered
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Contacts published: {}", report.contacts_published)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Results").map_err(|err| report!("failed to write report: {err}"))?;

    for item in &report.results {
        let status = match item.status {
            BackfillItemStatus::DryRunReady => "dry-run-ready",
            BackfillItemStatus::Published => "published",
            BackfillItemStatus::NoContacts => "no-contacts",
            BackfillItemStatus::MissingLink => "missing-link",
            BackfillItemStatus::Failed => "failed",
        };
        let link_display = item
            .link_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "-".to_owned());

        write!(
            output,
            "{}  status={status}  link_id={link_display}  discovered={}  published={}",
            item.macro_id, item.contacts_discovered, item.contacts_published
        )
        .map_err(|err| report!("failed to write report: {err}"))?;

        if let Some(error) = &item.error {
            write!(output, "  error={error}")
                .map_err(|err| report!("failed to write report: {err}"))?;
        }
        writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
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
