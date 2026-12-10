#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use rootcause::{Report, report};

use crate::core::{FetchBatchSize, FindUsedSfsReport, Outcome, PrefetchBatches, ProgressBatchSize};

/// Operator CLI for scanning email message HTML bodies to find referenced Static File Service UUIDs.
#[derive(Debug, Parser)]
#[command(
    name = "find_used_sfs_ids",
    about = "Scan email_messages.body_html_sanitized to find referenced Static File Service UUIDs"
)]
pub(crate) struct Cli {
    /// Target environment whose database and SFS domain will be scanned.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// SFS domain (HOST[:PORT]) to match in HTML bodies (defaults from StaticFileServiceUrl for --env; falls back to SFS_DOMAIN).
    #[arg(long = "sfs-domain", value_name = "HOST[:PORT]")]
    pub(crate) sfs_domain: Option<String>,

    /// Path to cache or load email message IDs (defaults to MESSAGE_IDS_FILE or message_ids.txt).
    #[arg(long = "message-ids-file", value_name = "PATH")]
    pub(crate) message_ids_file: Option<PathBuf>,

    /// Path to write discovered SFS UUIDs (defaults to USED_UUIDS_FILE or used_sfs_uuids.txt).
    #[arg(long = "used-uuids-file", value_name = "PATH")]
    pub(crate) used_uuids_file: Option<PathBuf>,

    /// Number of message bodies to fetch from PostgreSQL per batch (1..=10000; falls back to FETCH_BATCH_SIZE or 1000).
    #[arg(long = "fetch-batch-size", value_name = "1..=10000")]
    pub(crate) fetch_batch_size: Option<FetchBatchSize>,

    /// Number of messages to process between stderr progress updates (1..=100000; falls back to BATCH_SIZE or 1000).
    #[arg(
        long = "progress-batch-size",
        visible_alias = "batch-size",
        value_name = "1..=100000"
    )]
    pub(crate) progress_batch_size: Option<ProgressBatchSize>,

    /// Number of database batches to prefetch concurrently (1..=64; falls back to PREFETCH_BATCHES or 2).
    #[arg(long = "prefetch-batches", value_name = "1..=64")]
    pub(crate) prefetch_batches: Option<PrefetchBatches>,

    /// Replace an existing --used-uuids-file (and reset its resume checkpoint) instead of refusing.
    #[arg(long)]
    pub(crate) overwrite: bool,

    /// Approve replacing an existing --used-uuids-file without an interactive prompt (requires --overwrite).
    #[arg(long, requires = "overwrite")]
    pub(crate) yes: bool,

    /// Print the report as a single JSON document followed by a newline.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn needs_overwrite_confirmation(&self, existing_output: bool) -> bool {
        existing_output && self.overwrite && !self.yes
    }

    pub(crate) fn can_confirm_overwrite(
        &self,
        existing_output: bool,
        stdin_is_terminal: bool,
        stderr_is_terminal: bool,
    ) -> bool {
        !self.needs_overwrite_confirmation(existing_output)
            || (stdin_is_terminal && stderr_is_terminal)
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

/// Sanitized target details displayed in the interactive stderr overwrite prompt.
pub(crate) struct OverwriteConfirmationTarget<'a> {
    pub(crate) environment: Environment,
    pub(crate) database: &'a str,
    pub(crate) sfs_domain: &'a str,
    pub(crate) used_uuids_file: &'a Path,
    pub(crate) processed_file: &'a Path,
}

/// Request interactive confirmation on stderr before replacing an existing output file.
///
/// Displays only sanitized target details and output paths (never credentials or message HTML).
pub(crate) fn confirm_overwrite(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    target: &OverwriteConfirmationTarget<'_>,
) -> io::Result<bool> {
    writeln!(
        diagnostics,
        "About to replace existing output file for find_used_sfs_ids:"
    )?;
    writeln!(
        diagnostics,
        "  Action:           replace existing used SFS UUIDs output and reset resume checkpoint"
    )?;
    writeln!(diagnostics, "  Environment:      {}", target.environment)?;
    writeln!(diagnostics, "  Database:         {}", target.database)?;
    writeln!(diagnostics, "  SFS domain:       {}", target.sfs_domain)?;
    writeln!(
        diagnostics,
        "  Used UUIDs file:  {}",
        target.used_uuids_file.display()
    )?;
    writeln!(
        diagnostics,
        "  Checkpoint file:  {}",
        target.processed_file.display()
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

/// Render the scan report to stdout as a single JSON line or human-readable text.
pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &FindUsedSfsReport,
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
    writeln!(output, "Database: {}", report.database)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "SFS domain: {}", report.sfs_domain)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Message IDs file: {}", report.message_ids_file)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Used UUIDs file: {}", report.used_uuids_file)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Checkpoint file: {}", report.processed_file)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Fetch batch size: {}", report.fetch_batch_size)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Progress batch size: {}",
        report.progress_batch_size
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Prefetch batches: {}", report.prefetch_batches)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Message IDs source: {}",
        if report.message_ids_from_cache {
            "cached file"
        } else {
            "database"
        }
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Total message IDs: {}", report.total_message_ids)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Previously processed: {}",
        report.previously_processed
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Messages processed: {}", report.messages_processed)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Existing UUIDs loaded: {}",
        report.existing_uuids_loaded
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "New UUIDs found: {}", report.new_uuids_found)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Total unique UUIDs: {}", report.total_unique_uuids)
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
            Outcome::OperationalFailure => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}
