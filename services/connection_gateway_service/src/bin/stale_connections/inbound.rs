#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::num::NonZeroU64;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use connection_gateway::constants::DEFAULT_TIMEOUT_THRESHOLD;
use macro_env::Environment;

use crate::core::{CleanupReport, Mode};

const DEFAULT_TIMEOUT_MS: NonZeroU64 =
    NonZeroU64::new(DEFAULT_TIMEOUT_THRESHOLD).expect("DEFAULT_TIMEOUT_THRESHOLD is non-zero");

#[derive(Debug, Parser)]
#[command(
    name = "stale_connections",
    about = "Scan and optionally delete stale WebSocket connections in DynamoDB"
)]
pub(crate) struct Cli {
    /// Target environment whose connection gateway table to scan.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// DynamoDB table name. Defaults to CONNECTION_GATEWAY_TABLE, or
    /// connection-gateway-table when --env local is selected.
    #[arg(long)]
    pub(crate) table: Option<String>,

    /// Inactivity threshold in milliseconds before a connection is considered stale.
    #[arg(long, default_value_t = DEFAULT_TIMEOUT_MS)]
    pub(crate) timeout_ms: NonZeroU64,

    /// Delete stale connections. By default, scan and report only (dry run).
    #[arg(long)]
    pub(crate) execute: bool,

    /// Approve deletion without an interactive prompt (requires --execute).
    #[arg(long, requires = "execute")]
    pub(crate) yes: bool,

    /// Print the report as a single JSON document.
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

pub(crate) fn confirm_delete(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    table: &str,
    stale_count: usize,
) -> io::Result<bool> {
    let noun = if stale_count == 1 {
        "connection"
    } else {
        "connections"
    };
    write!(
        diagnostics,
        "Delete {stale_count} stale {noun} from table {table} in {environment}? Type 'yes' to confirm: "
    )?;
    diagnostics.flush()?;

    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(matches!(answer.as_str(), "yes\n" | "yes\r\n"))
}

pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &CleanupReport,
) -> anyhow::Result<()> {
    if json {
        serde_json::to_writer(&mut output, report)?;
        writeln!(output)?;
        output.flush()?;
        return Ok(());
    }

    let stale_pct = if report.total_connections > 0 {
        (report.stale_connections as f64 / report.total_connections as f64) * 100.0
    } else {
        0.0
    };
    let mode_label = match report.mode {
        Mode::DryRun => "dry-run",
        Mode::Execute => "execute",
    };

    writeln!(output, "Environment: {}", report.environment)?;
    writeln!(output, "Table: {}", report.table)?;
    writeln!(output, "Mode: {mode_label}")?;
    writeln!(output, "Timeout threshold: {} ms", report.timeout_ms)?;
    writeln!(
        output,
        "Scanned at: {}",
        report.scanned_at.format("%Y-%m-%d %H:%M:%S UTC")
    )?;
    writeln!(output)?;
    writeln!(output, "Summary")?;
    writeln!(output, "Total connections: {}", report.total_connections)?;
    writeln!(
        output,
        "Stale connections: {} ({stale_pct:.1}%)",
        report.stale_connections
    )?;
    if report.skipped_items > 0 {
        writeln!(output, "Skipped malformed items: {}", report.skipped_items)?;
    }

    if report.mode == Mode::Execute {
        writeln!(
            output,
            "Deleted connections: {}",
            report.deleted_connections
        )?;
        writeln!(output, "Failed deletions: {}", report.failed_deletions)?;
    }

    writeln!(output)?;
    writeln!(output, "Stale connections by entity type")?;
    if report.stale_by_entity_type.is_empty() {
        writeln!(output, "(none)")?;
    } else {
        for entry in &report.stale_by_entity_type {
            writeln!(
                output,
                "{:<20} {:>10}",
                entry.entity_type, entry.stale_connections
            )?;
        }
    }

    output.flush()?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Failed,
    Refused,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}
