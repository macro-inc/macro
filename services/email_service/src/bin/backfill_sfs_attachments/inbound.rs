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
    BackfillMode, BackfillReport, Outcome, UploadConcurrency, confirmation_scope,
    parse_upload_concurrency,
};

/// Operator CLI for backfilling Gmail media email attachments to SFS and PostgreSQL.
#[derive(Debug, Parser)]
#[command(
    name = "backfill_sfs_attachments",
    about = "Plan or backfill pending Gmail media attachments to SFS and email_attachments_sfs"
)]
pub(crate) struct Cli {
    /// Target environment whose database, SFS, and FusionAuth endpoints will be used.
    #[arg(long, value_enum)]
    pub(crate) env: TargetEnv,

    /// Macro user ID(s) to backfill (repeatable or comma-separated). Falls back to MACRO_IDS when omitted.
    #[arg(
        long = "macro-id",
        value_name = "MACRO_USER_ID",
        value_delimiter = ',',
        value_parser = parse_macro_user_id
    )]
    pub(crate) macro_ids: Vec<MacroUserIdStr<'static>>,

    /// Optional Static File Service base URL override (validated against --env).
    #[arg(long = "sfs-url", value_name = "URL")]
    pub(crate) sfs_url: Option<String>,

    /// Optional FusionAuth base URL override (falls back to FUSIONAUTH_BASE_URL; validated against --env).
    #[arg(long = "fusionauth-base-url", value_name = "URL")]
    pub(crate) fusionauth_base_url: Option<String>,

    /// Concurrent attachment uploads per user (1..=100; default 10, falls back to UPLOAD_CONCURRENCY).
    #[arg(
        long = "upload-concurrency",
        value_name = "1..=100",
        value_parser = parse_upload_concurrency
    )]
    pub(crate) upload_concurrency: Option<UploadConcurrency>,

    /// Download from Gmail, upload to SFS, and insert into email_attachments_sfs. By default, runs read-only dry-run planning.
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

/// Sanitized target details displayed in the interactive stderr confirmation prompt.
pub(crate) struct ConfirmationTarget<'a> {
    pub(crate) environment: Environment,
    pub(crate) database: &'a str,
    pub(crate) sfs_url: &'a str,
    pub(crate) fusionauth_base_url: &'a str,
    pub(crate) macro_ids: &'a [MacroUserIdStr<'static>],
    pub(crate) upload_concurrency: UploadConcurrency,
}

/// Request interactive confirmation on stderr before opening live clients or writing attachments.
///
/// Displays only sanitized target details, action, concurrency, and user count
/// (never raw macro IDs, email addresses, credentials, API keys, or OAuth secrets).
pub(crate) fn confirm_execute(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    target: &ConfirmationTarget<'_>,
) -> io::Result<bool> {
    let scope = confirmation_scope(target.macro_ids);

    writeln!(
        diagnostics,
        "About to download pending Gmail attachments, upload to SFS, and insert email_attachments_sfs rows:"
    )?;
    writeln!(diagnostics, "  Environment:        {}", target.environment)?;
    writeln!(diagnostics, "  Database:           {}", target.database)?;
    writeln!(diagnostics, "  SFS URL:            {}", target.sfs_url)?;
    writeln!(
        diagnostics,
        "  FusionAuth URL:     {}",
        target.fusionauth_base_url
    )?;
    writeln!(diagnostics, "  Users:              {scope}")?;
    writeln!(
        diagnostics,
        "  Upload concurrency: {}",
        target.upload_concurrency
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

/// Render the attachment backfill report to stdout as a single JSON line or human-readable text.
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
    writeln!(output, "SFS URL: {}", report.sfs_url)
        .map_err(|err| report!("failed to write report: {err}"))?;
    if let Some(fusionauth_url) = &report.fusionauth_base_url {
        writeln!(output, "FusionAuth URL: {fusionauth_url}")
            .map_err(|err| report!("failed to write report: {err}"))?;
    }
    writeln!(output, "Upload concurrency: {}", report.upload_concurrency)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Summary").map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Total users: {}", report.total_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Succeeded users: {}", report.succeeded_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Users without attachments: {}",
        report.users_without_attachments
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(output, "Failed users: {}", report.failed_users)
        .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Pending attachments: {}",
        report.total_pending_attachments
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Uploaded attachments: {}",
        report.total_uploaded_attachments
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Skipped attachments: {}",
        report.total_skipped_attachments
    )
    .map_err(|err| report!("failed to write report: {err}"))?;
    writeln!(
        output,
        "Failed attachments: {}",
        report.total_failed_attachments
    )
    .map_err(|err| report!("failed to write report: {err}"))?;

    if !report.results.is_empty() {
        writeln!(output).map_err(|err| report!("failed to write report: {err}"))?;
        writeln!(output, "Results").map_err(|err| report!("failed to write report: {err}"))?;
        for item in &report.results {
            write!(
                output,
                "{}  status={}  pending={}  uploaded={}  skipped={}  failed={}",
                item.macro_id,
                item.status.label(),
                item.pending_attachments,
                item.uploaded_attachments,
                item.skipped_attachments,
                item.failed_attachments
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
