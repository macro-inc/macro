#[cfg(test)]
mod test;

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use rootcause::{Report, report};

use crate::core::{ExtractionConcurrency, FindUnusedSfsReport, Outcome};

/// Operator CLI for comparing all `email_sfs_mappings` UUIDs against used SFS UUIDs.
#[derive(Debug, Parser)]
#[command(
    name = "find_unused_sfs_ids",
    about = "Compare email_sfs_mappings UUIDs against used SFS UUIDs to find unused orphans"
)]
pub(crate) struct Cli {
    /// Target environment whose database or cached mapping artifacts will be compared.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Path to the file containing used SFS UUIDs (defaults to USED_UUIDS_FILE or used_sfs_uuids.txt).
    #[arg(long = "used-uuids-file", value_name = "PATH")]
    pub(crate) used_uuids_file: Option<PathBuf>,

    /// Path to cache or reuse all mapping SFS UUIDs (defaults to ALL_MAPPINGS_FILE or all_sfs_mappings.txt).
    #[arg(long = "all-mappings-file", value_name = "PATH")]
    pub(crate) all_mappings_file: Option<PathBuf>,

    /// Path to write unused SFS UUIDs (defaults to UNUSED_UUIDS_FILE or unused_sfs_uuids.txt).
    #[arg(long = "unused-uuids-file", value_name = "PATH")]
    pub(crate) unused_uuids_file: Option<PathBuf>,

    /// Concurrency for UUID extraction (1..=1000; falls back to EXTRACTION_CONCURRENCY or 100).
    #[arg(long = "extraction-concurrency", value_name = "1..=1000")]
    pub(crate) extraction_concurrency: Option<ExtractionConcurrency>,

    /// Replace an existing --unused-uuids-file instead of refusing.
    #[arg(long)]
    pub(crate) overwrite: bool,

    /// Approve replacing an existing --unused-uuids-file without an interactive prompt (requires --overwrite).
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
    pub(crate) database: Option<&'a str>,
    pub(crate) cache_reused: bool,
    pub(crate) used_uuids_file: &'a Path,
    pub(crate) all_mappings_file: &'a Path,
    pub(crate) unused_uuids_file: &'a Path,
}

/// Request interactive confirmation on stderr before replacing an existing output file.
///
/// Displays only sanitized target details and artifact paths (never credentials or raw URLs).
pub(crate) fn confirm_overwrite(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    target: &OverwriteConfirmationTarget<'_>,
) -> io::Result<bool> {
    writeln!(
        diagnostics,
        "About to replace existing output file for find_unused_sfs_ids:"
    )?;
    writeln!(
        diagnostics,
        "  Action:             replace existing unused SFS UUIDs output file"
    )?;
    writeln!(diagnostics, "  Environment:        {}", target.environment)?;
    match (target.database, target.cache_reused) {
        (Some(db), true) => writeln!(
            diagnostics,
            "  Database:           {db} (not connected; reusing cached mappings)"
        )?,
        (Some(db), false) => writeln!(diagnostics, "  Database:           {db}")?,
        (None, _) => writeln!(
            diagnostics,
            "  Database:           not connected (reusing cached mappings)"
        )?,
    }
    writeln!(
        diagnostics,
        "  Used UUIDs file:    {}",
        target.used_uuids_file.display()
    )?;
    writeln!(
        diagnostics,
        "  All mappings file:  {}",
        target.all_mappings_file.display()
    )?;
    writeln!(
        diagnostics,
        "  Unused UUIDs file:  {}",
        target.unused_uuids_file.display()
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

/// Render the comparison report to stdout as a single JSON line or human-readable text.
pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &FindUnusedSfsReport,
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
    match report.database.as_deref() {
        Some(db) => writeln!(output, "Database: {db}"),
        None => writeln!(output, "Database: not connected (cached mappings reused)"),
    }
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Used UUIDs file: {}", report.used_uuids_file)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "All mappings file: {}", report.all_mappings_file)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Unused UUIDs file: {}", report.unused_uuids_file)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Extraction concurrency: {}",
        report.extraction_concurrency
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "All mappings source: {}",
        if report.cache_reused {
            "cached file"
        } else {
            "database"
        }
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Total used UUIDs: {}", report.total_used_uuids)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Total mapping UUIDs: {}",
        report.total_mapping_uuids
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Unused UUIDs: {}", report.unused_uuids)
        .map_err(|err| report!("failed to write report: {err}"))?;
    match report.unused_percentage {
        Some(pct) => writeln!(output, "Percentage unused: {pct:.2}%"),
        None => writeln!(output, "Percentage unused: N/A (no mappings)"),
    }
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
