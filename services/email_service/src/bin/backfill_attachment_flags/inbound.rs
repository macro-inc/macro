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
    BackfillMode, BackfillReport, BackfillScope, BlockNumber, BlocksPerBatch, Concurrency, Outcome,
    PassReport, parse_block_number, parse_blocks_per_batch, parse_concurrency,
};

/// Operator CLI for backfilling `email_threads.has_pdf_attachment`,
/// `has_image_attachment`, and `has_document_attachment`.
#[derive(Debug, Parser)]
#[command(
    name = "backfill_attachment_flags",
    about = "Backfill email_threads PDF, image, and document attachment flags"
)]
pub(crate) struct Cli {
    /// Target environment whose database will be used.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Macro user ID(s) for a canary per-mailbox pass (repeatable or comma-separated).
    /// Conflicts with --all-blocks and --end-block. Falls back to MACRO_IDS when neither scope flag is passed.
    #[arg(
        long = "macro-id",
        value_name = "MACRO_USER_ID",
        value_delimiter = ',',
        value_parser = parse_macro_user_id,
        conflicts_with_all = ["all_blocks", "end_block"]
    )]
    pub(crate) macro_ids: Vec<MacroUserIdStr<'static>>,

    /// Explicitly opt in to the heap-block table pass over email_attachments.
    /// Conflicts with --macro-id. Required with --execute when --macro-id / MACRO_IDS is omitted.
    #[arg(long = "all-blocks", conflicts_with = "macro_ids")]
    pub(crate) all_blocks: bool,

    /// Number of users processed concurrently in the canary pass (1..=50; default 1, falls back to CONCURRENCY).
    #[arg(long, value_name = "1..=50", value_parser = parse_concurrency)]
    pub(crate) concurrency: Option<Concurrency>,

    /// Heap block of email_attachments to start or resume at (default 0, falls back to START_BLOCK).
    #[arg(long = "start-block", value_name = "BLOCK", value_parser = parse_block_number)]
    pub(crate) start_block: Option<BlockNumber>,

    /// Exclusive heap block to stop before in the block pass (strictly greater than --start-block; falls back to END_BLOCK).
    #[arg(
        long = "end-block",
        value_name = "BLOCK",
        value_parser = parse_block_number,
        conflicts_with = "macro_ids"
    )]
    pub(crate) end_block: Option<BlockNumber>,

    /// Heap blocks of email_attachments each batch reads (1..=2000; default 50, falls back to BLOCKS_PER_BATCH).
    #[arg(
        long = "blocks-per-batch",
        value_name = "1..=2000",
        value_parser = parse_blocks_per_batch
    )]
    pub(crate) blocks_per_batch: Option<BlocksPerBatch>,

    /// Pause between heap-block batches in milliseconds (default 200, falls back to PAUSE_MS).
    #[arg(long = "pause-ms", value_name = "MS")]
    pub(crate) pause_ms: Option<u64>,

    /// Update email_threads attachment-kind flags in PostgreSQL.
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

/// Request interactive confirmation on stderr before updating attachment flags.
///
/// Displays only sanitized target details, pass scope, and batch/concurrency knobs
/// (never raw macro IDs, emails, or database credentials).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    database: &str,
    scope: &BackfillScope,
    concurrency: Concurrency,
) -> io::Result<bool> {
    let scope_label = scope.confirmation_scope();
    let knobs = scope.confirmation_knobs(concurrency);
    write!(
        diagnostics,
        "Backfill attachment flags (set email_threads.has_pdf_attachment, has_image_attachment, has_document_attachment = true) for {scope_label} ({knobs}) against {database} in {environment}? Type 'yes' to confirm: "
    )?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the attachment flag backfill report to stdout as a single JSON line or human-readable text.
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

    match &report.pass {
        PassReport::Users(users) => {
            writeln!(output, "Pass: users")
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Total users: {}", users.total_users)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Succeeded users: {}", users.succeeded_users)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Users without links: {}", users.no_link_users)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Failed users: {}", users.failed_users)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Links processed: {}", users.total_links)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(
                output,
                "Unflagged threads: {}",
                users.total_unflagged_threads
            )
            .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Flagged threads: {}", users.total_flagged_threads)
                .map_err(|err| report!("failed to write report: {err}"))?;

            if !users.results.is_empty() {
                writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
                writeln!(output, "Results")
                    .map_err(|err| report!("failed to write report: {err}"))?;
                for item in &users.results {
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
        }
        PassReport::Blocks(blocks) => {
            writeln!(output, "Pass: blocks")
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Blocks per batch: {}", blocks.blocks_per_batch)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Pause ms: {}", blocks.pause_ms)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Table blocks: {}", blocks.table_blocks)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(
                output,
                "Block range: {}..{}",
                blocks.start_block, blocks.end_block
            )
            .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Batches completed: {}", blocks.batches_completed)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Timeout splits: {}", blocks.timeout_splits)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(
                output,
                "Unflagged thread updates: {}",
                blocks.unflagged_thread_updates
            )
            .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(
                output,
                "Flagged thread updates: {}",
                blocks.flagged_thread_updates
            )
            .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(
                output,
                "Skipped as locked: {}",
                blocks.skipped_locked_updates
            )
            .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Completed: {}", blocks.completed)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Reached table end: {}", blocks.reached_table_end)
                .map_err(|err| report!("failed to write report: {err}"))?;
            writeln!(output, "Next start block: {}", blocks.next_start_block)
                .map_err(|err| report!("failed to write report: {err}"))?;
            if let Some(error) = &blocks.error {
                writeln!(output, "Error: {error}")
                    .map_err(|err| report!("failed to write report: {err}"))?;
            }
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
