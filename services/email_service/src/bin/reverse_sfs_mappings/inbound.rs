#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use rootcause::{Report, report};
use uuid::Uuid;

use crate::core::{BatchSize, Mode, Outcome, ReverseSfsReport, ScopeKind};

/// Operator CLI for reversing Static File Service URL mappings in email message HTML bodies.
#[derive(Debug, Parser)]
#[command(
    name = "reverse_sfs_mappings",
    about = "Reverse Static File Service URL mappings in email_messages.body_html_sanitized"
)]
pub(crate) struct Cli {
    /// Target environment whose database will be scanned or updated.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Filter messages by link UUID (repeatable or comma-separated; falls back to LINK_IDS).
    #[arg(
        long = "link-id",
        value_name = "UUID",
        value_delimiter = ',',
        conflicts_with = "all_links"
    )]
    pub(crate) link_ids: Vec<Uuid>,

    /// Explicitly opt in to processing all messages across every link (conflicts with --link-id).
    #[arg(long = "all-links", conflicts_with = "link_ids")]
    pub(crate) all_links: bool,

    /// Number of messages to process per batch (1..=1000; falls back to BATCH_SIZE or 10).
    #[arg(long = "batch-size", value_name = "1..=1000")]
    pub(crate) batch_size: Option<BatchSize>,

    /// Starting offset into the message ID list for pause/resume (falls back to OFFSET or 0).
    #[arg(long, value_name = "N")]
    pub(crate) offset: Option<usize>,

    /// Perform live PostgreSQL updates. By default, scan read-only and report planned updates (dry run).
    #[arg(long)]
    pub(crate) execute: bool,

    /// Approve live database rewrites without an interactive prompt (requires --execute).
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

/// Sanitized target details displayed in the interactive stderr confirmation prompt.
pub(crate) struct ConfirmationTarget<'a> {
    pub(crate) environment: Environment,
    pub(crate) database: &'a str,
    pub(crate) scope: &'a str,
    pub(crate) batch_size: BatchSize,
    pub(crate) offset: usize,
}

/// Request interactive confirmation on stderr before opening a write-capable DB pool.
///
/// Displays only sanitized target details and run parameters (never credentials or message HTML).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    target: &ConfirmationTarget<'_>,
) -> io::Result<bool> {
    writeln!(
        diagnostics,
        "About to rewrite email_messages.body_html_sanitized in PostgreSQL:"
    )?;
    writeln!(diagnostics, "  Action:      reverse SFS URL mappings")?;
    writeln!(diagnostics, "  Environment: {}", target.environment)?;
    writeln!(diagnostics, "  Database:    {}", target.database)?;
    writeln!(diagnostics, "  Scope:       {}", target.scope)?;
    writeln!(diagnostics, "  Batch size:  {}", target.batch_size)?;
    writeln!(diagnostics, "  Offset:      {}", target.offset)?;
    write!(diagnostics, "Type 'yes' to confirm: ")?;
    diagnostics.flush()?;

    let mut answer = String::new();
    let bytes_read = input.read_line(&mut answer)?;
    if bytes_read == 0 {
        return Ok(false);
    }

    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

/// Render the reversal report to stdout as a single JSON line or human-readable text.
pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &ReverseSfsReport,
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
    let scope_label = match (report.scope, report.link_count) {
        (ScopeKind::AllLinks, _) => "all messages".to_owned(),
        (ScopeKind::Links, Some(1)) => "1 link ID".to_owned(),
        (ScopeKind::Links, Some(count)) => format!("{count} link IDs"),
        (ScopeKind::Links, None) => "filtered links".to_owned(),
    };

    writeln!(output, "Environment: {}", report.environment)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Mode: {mode_label}")
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Database: {}", report.database)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Scope: {scope_label}")
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Batch size: {}", report.batch_size)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Offset: {}", report.offset)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Total messages: {}", report.total_messages)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Messages scanned: {}", report.messages_scanned)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Messages with SFS URLs: {}",
        report.messages_with_sfs_urls
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Messages would update: {}",
        report.messages_would_update
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Messages updated: {}", report.messages_updated)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "URLs reversed: {}", report.urls_reversed)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "URLs not found: {}", report.urls_not_found)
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
