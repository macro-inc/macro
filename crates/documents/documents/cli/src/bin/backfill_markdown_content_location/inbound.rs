use std::ffi::OsString;
use std::io::{self, BufRead, Write};
use std::num::NonZeroUsize;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, ValueEnum};
use documents_core::markdown_backfill::{
    MarkdownBackfillOptions, MarkdownBackfillReport, MarkdownBackfillStats,
};
use macro_env::Environment;

use super::target::{Target, check_process_overrides};

/// Backfill markdown document content lifecycle from sync-service state.
///
/// Previews call sync-service /exists, which can persist a document ID in a
/// cold Durable Object. Apply is required to update lifecycle fields or
/// initialize a sync snapshot.
#[derive(Clone, Debug, Parser)]
#[command(version, about)]
pub(super) struct Cli {
    /// Deployment to target.
    #[arg(long, value_enum)]
    pub(super) env: Deployment,

    /// Approve an apply without an interactive prompt.
    #[arg(long)]
    yes: bool,

    /// Persist updates. Omit for dry-run.
    #[arg(long)]
    apply: bool,

    /// Initialize sync-service for missing markdown documents from S3 source bytes.
    #[arg(long)]
    initialize_missing: bool,

    /// Candidate rows fetched per DB batch.
    #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(i64).range(1..))]
    batch_size: i64,

    /// Concurrent per-document sync/S3/init operations per batch.
    #[arg(long, default_value = "10")]
    concurrency: NonZeroUsize,

    /// Retries after the first sync-service exists attempt.
    #[arg(long, default_value_t = 2)]
    exists_retries: usize,

    /// Per-attempt sync-service exists timeout in seconds.
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..))]
    exists_timeout_secs: u64,

    /// Optional maximum candidate rows to scan.
    #[arg(long)]
    limit: Option<usize>,

    /// Optional exclusive document id cursor.
    #[arg(long)]
    start_after: Option<String>,
}

impl Cli {
    pub(super) fn needs_confirmation(&self) -> bool {
        self.apply && !self.yes
    }

    pub(super) fn preflight(
        &self,
        interactive: bool,
        env_keys: impl IntoIterator<Item = OsString>,
    ) -> anyhow::Result<()> {
        check_process_overrides(env_keys)?;
        anyhow::ensure!(
            !self.needs_confirmation() || interactive,
            "--apply requires a terminal or --yes",
        );
        Ok(())
    }

    pub(super) fn options(&self) -> MarkdownBackfillOptions {
        MarkdownBackfillOptions {
            apply: self.apply,
            batch_size: self.batch_size,
            concurrency: self.concurrency.get(),
            exists_retries: self.exists_retries,
            exists_timeout: Duration::from_secs(self.exists_timeout_secs),
            limit: self.limit,
            start_after: self.start_after.clone(),
            initialize_missing: self.initialize_missing,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum Deployment {
    Dev,
    Prod,
}

impl From<Deployment> for Environment {
    fn from(value: Deployment) -> Self {
        match value {
            Deployment::Dev => Self::Develop,
            Deployment::Prod => Self::Production,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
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

pub(super) fn confirm(
    mut input: impl BufRead,
    mut progress: impl Write,
    target: &Target,
    database_host: &str,
    initialize_missing: bool,
) -> bool {
    let response = match target.environment {
        Environment::Production => "prod backfill",
        Environment::Develop | Environment::Local => "y",
    };
    let prompt = (|| -> io::Result<()> {
        writeln!(
            progress,
            "Apply markdown backfill to {}: update Document.contentState/contentLocation in Postgres {database_host}/macrodb using sync service {}.",
            target.environment, target.sync,
        )?;
        if initialize_missing {
            writeln!(
                progress,
                "Initialize missing sync documents from s3://{} using lexical service {}.",
                target.bucket, target.lexical,
            )?;
        }
        writeln!(progress, "Type '{response}' to continue:")?;
        progress.flush()
    })();

    let mut answer = String::new();
    prompt.is_ok()
        && input.read_line(&mut answer).is_ok_and(|bytes| bytes > 0)
        && answer.ends_with('\n')
        && answer.trim_end_matches(['\r', '\n']) == response
}

pub(super) fn write_summary(
    mut output: impl Write,
    report: &MarkdownBackfillReport,
    apply: bool,
) -> io::Result<()> {
    let MarkdownBackfillStats {
        scanned,
        sync_exists,
        sync_missing,
        would_update,
        updated,
        would_initialize,
        initialized,
        object_missing,
        object_read_errors,
        invalid_utf8,
        initialize_errors,
        missing_document_instance,
        sync_errors,
    } = report.stats;

    writeln!(output, "\nMarkdown backfill summary")?;
    writeln!(output, "  apply: {apply}")?;
    writeln!(output, "  scanned: {scanned}")?;
    writeln!(output, "  sync_exists: {sync_exists}")?;
    writeln!(output, "  sync_missing: {sync_missing}")?;
    writeln!(output, "  would_update: {would_update}")?;
    writeln!(output, "  updated: {updated}")?;
    writeln!(output, "  would_initialize: {would_initialize}")?;
    writeln!(output, "  initialized: {initialized}")?;
    writeln!(output, "  object_missing: {object_missing}")?;
    writeln!(output, "  object_read_errors: {object_read_errors}")?;
    writeln!(output, "  invalid_utf8: {invalid_utf8}")?;
    writeln!(output, "  initialize_errors: {initialize_errors}")?;
    writeln!(
        output,
        "  missing_document_instance: {missing_document_instance}"
    )?;
    writeln!(output, "  sync_errors: {sync_errors}")?;
    writeln!(output, "  last_id: {:?}", report.last_id)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{CommandFactory as _, error::ErrorKind};

    #[test]
    fn clap_grammar_and_default_mode() {
        Cli::command().debug_assert();

        let cli =
            Cli::try_parse_from(["backfill", "--env", "dev", "--yes", "--initialize-missing"])
                .expect("valid dry run");
        assert_eq!(cli.env, Deployment::Dev);
        assert!(!cli.options().apply);
        assert!(cli.options().initialize_missing);
        assert!(!cli.needs_confirmation());

        let cli = Cli::try_parse_from([
            "backfill",
            "--env",
            "prod",
            "--apply",
            "--limit",
            "25",
            "--start-after",
            "cursor",
        ])
        .expect("valid apply");
        assert_eq!(cli.env, Deployment::Prod);
        assert!(cli.options().apply);
        assert_eq!(cli.options().limit, Some(25));
        assert_eq!(cli.options().start_after.as_deref(), Some("cursor"));
        assert!(cli.needs_confirmation());
    }

    #[test]
    fn clap_rejects_invalid_and_conflicting_arguments() {
        for (args, expected) in [
            (
                &["backfill", "--apply"][..],
                ErrorKind::MissingRequiredArgument,
            ),
            (&["backfill", "--env", "local"], ErrorKind::InvalidValue),
            (
                &["backfill", "--env", "dev", "--env", "prod"],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["backfill", "--env", "dev", "--batch-size", "0"],
                ErrorKind::ValueValidation,
            ),
            (
                &["backfill", "--env", "dev", "--exists-timeout-secs", "0"],
                ErrorKind::ValueValidation,
            ),
            (&["backfill", "--help"], ErrorKind::DisplayHelp),
        ] {
            assert_eq!(
                Cli::try_parse_from(args).expect_err("clap response").kind(),
                expected
            );
        }
    }

    #[test]
    fn preflight_requires_a_terminal_or_explicit_approval_for_apply() {
        let apply =
            Cli::try_parse_from(["backfill", "--env", "prod", "--apply"]).expect("valid apply");
        assert!(apply.preflight(false, []).is_err());
        assert!(apply.preflight(true, []).is_ok());

        let approved = Cli::try_parse_from(["backfill", "--env", "prod", "--apply", "--yes"])
            .expect("valid approved apply");
        assert!(approved.preflight(false, []).is_ok());
        assert!(approved.preflight(false, ["DATABASE_URL".into()]).is_err());

        let preview = Cli::try_parse_from(["backfill", "--env", "prod"]).expect("valid dry run");
        assert!(preview.preflight(false, []).is_ok());
    }

    #[test]
    fn confirmation_declines_refusal_and_eof() {
        let target = Target::new(Deployment::Prod);
        for (answer, approved) in [
            ("prod backfill\n", true),
            ("y\n", false),
            ("no\n", false),
            ("", false),
            ("prod backfill", false),
        ] {
            let mut stderr = Vec::new();
            assert_eq!(
                confirm(answer.as_bytes(), &mut stderr, &target, "db", false),
                approved,
            );
        }
    }

    #[test]
    fn prompt_and_report_use_separate_streams() {
        let target = Target::new(Deployment::Dev);
        let mut stderr = Vec::new();
        assert!(confirm(&b"y\n"[..], &mut stderr, &target, "db", true));

        let mut stdout = Vec::new();
        write_summary(
            &mut stdout,
            &MarkdownBackfillReport {
                stats: MarkdownBackfillStats {
                    scanned: 1,
                    ..Default::default()
                },
                last_id: Some("cursor".into()),
            },
            false,
        )
        .expect("write summary");

        let result = String::from_utf8(stdout).expect("UTF-8 summary");
        assert!(result.contains("scanned: 1"));
        assert!(result.contains("last_id: Some(\"cursor\")"));
        assert!(!result.contains("Type 'y'"));

        let diagnostics = String::from_utf8(stderr).expect("UTF-8 prompt");
        assert!(diagnostics.contains("Apply markdown backfill to dev"));
        assert!(diagnostics.contains("db/macrodb"));
        assert!(diagnostics.contains(&target.sync.to_string()));
        assert!(diagnostics.contains(&target.lexical.to_string()));
        assert!(diagnostics.contains(target.bucket));
        assert!(!diagnostics.contains("last_id"));
    }

    #[test]
    fn process_status_distinguishes_a_refusal() {
        assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
        assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
        assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
    }
}
