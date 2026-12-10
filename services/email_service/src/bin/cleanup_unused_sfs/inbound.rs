#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use rootcause::{Report, report};
use thiserror::Error;

use crate::core::{BatchSize, CleanupReport, Mode, Outcome, validate_uuids_file_path};

/// Operator CLI for deleting unused Static File Service files and their database mappings.
#[derive(Debug, Parser)]
#[command(
    name = "cleanup_unused_sfs",
    about = "Validate and delete unused Static File Service files and email_sfs_mappings rows"
)]
pub(crate) struct Cli {
    /// Target environment whose SFS endpoint and database will be used.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Path to newline-delimited UUIDs file (defaults to UNUSED_UUIDS_FILE or unused_sfs_uuids.txt).
    #[arg(
        long = "uuids-file",
        value_name = "PATH",
        value_parser = parse_uuids_file_arg
    )]
    pub(crate) uuids_file: Option<PathBuf>,

    /// Optional Static File Service base URL override (validated against --env).
    #[arg(long = "sfs-url", value_name = "URL")]
    pub(crate) sfs_url: Option<String>,

    /// Optional destination URL prefix override (must share origin with --sfs-url and end with /file/).
    #[arg(long = "destination-url-prefix", value_name = "URL")]
    pub(crate) destination_url_prefix: Option<String>,

    /// Number of UUIDs per SFS bulk-delete request (1..=100; defaults to BULK_BATCH_SIZE or 50).
    #[arg(long = "batch-size", value_name = "1..=100")]
    pub(crate) batch_size: Option<BatchSize>,

    /// Maximum number of concurrent bulk-delete batches (defaults to BULK_CONCURRENCY or 5).
    #[arg(long, value_name = "N")]
    pub(crate) concurrency: Option<NonZeroUsize>,

    /// Perform live SFS and PostgreSQL deletions. By default, validate UUIDs and preview only (dry run).
    #[arg(long)]
    pub(crate) execute: bool,

    /// Approve destructive deletions without an interactive prompt (requires --execute).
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

/// Argument parsing error for `--uuids-file`.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("invalid --uuids-file path: {reason}")]
pub(crate) struct UuidsFileArgError {
    reason: &'static str,
}

pub(crate) fn parse_uuids_file_arg(raw: &str) -> Result<PathBuf, UuidsFileArgError> {
    validate_uuids_file_path(raw).map_err(|reason| UuidsFileArgError { reason })
}

/// Sanitized target details displayed in the interactive stderr confirmation prompt.
pub(crate) struct ConfirmationTarget<'a> {
    pub(crate) environment: Environment,
    pub(crate) database: &'a str,
    pub(crate) sfs_url: &'a str,
    pub(crate) destination_url_prefix: &'a str,
    pub(crate) uuids_file: &'a str,
    pub(crate) uuid_count: usize,
}

/// Request interactive confirmation on stderr before connecting or deleting any files.
///
/// Displays only sanitized target details and counts (never credentials or auth keys).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    target: &ConfirmationTarget<'_>,
) -> io::Result<bool> {
    let noun = if target.uuid_count == 1 {
        "UUID"
    } else {
        "UUIDs"
    };

    writeln!(
        diagnostics,
        "About to permanently delete {} {noun} from SFS and email_sfs_mappings:",
        target.uuid_count
    )?;
    writeln!(
        diagnostics,
        "  Environment:            {}",
        target.environment
    )?;
    writeln!(diagnostics, "  Database:               {}", target.database)?;
    writeln!(diagnostics, "  SFS URL:                {}", target.sfs_url)?;
    writeln!(
        diagnostics,
        "  Destination URL prefix: {}",
        target.destination_url_prefix
    )?;
    writeln!(
        diagnostics,
        "  UUIDs file:             {}",
        target.uuids_file
    )?;
    write!(diagnostics, "Type 'yes' to confirm: ")?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the cleanup report to stdout as a single JSON line or human-readable text.
pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &CleanupReport,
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
    let database_label = report.database.as_deref().unwrap_or("(not configured)");

    writeln!(output, "Environment: {}", report.environment)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Mode: {mode_label}")
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Database: {database_label}")
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "SFS URL: {}", report.sfs_url)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Destination URL prefix: {}",
        report.destination_url_prefix
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "UUIDs file: {}", report.uuids_file)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Batch size: {}", report.batch_size)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Concurrency: {}", report.concurrency)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Total UUIDs: {}", report.total_uuids)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Processed: {}", report.processed)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "SFS deleted: {}", report.sfs_deleted)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "SFS already deleted: {}",
        report.sfs_already_deleted
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "SFS failed: {}", report.sfs_failed)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "DB deleted: {}", report.db_deleted)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "DB failed: {}", report.db_failed)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Read errors: {}", report.read_errors)
        .map_err(|err| report!("failed to write report: {err}"))?;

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
