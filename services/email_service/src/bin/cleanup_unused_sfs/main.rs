//! Operator CLI for validating and deleting unused Static File Service files
//! and their `public.email_sfs_mappings` rows.

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, BufReader, IsTerminal as _, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;

use clap::Parser as _;
use futures::stream::Stream;
use macro_env::Environment;
use rootcause::{Report, report};
use tracing_subscriber::util::SubscriberInitExt as _;
use uuid::Uuid;

use crate::core::{
    BatchSize, CleanupProgress, CleanupRequest, ConfigError, MappingStore, Mode, Outcome,
    SfsDeleter, TargetRefusal, ValidatedDestinationUrlPrefix, ValidatedInternalAuthKey,
    ValidatedPostgresTarget, ValidatedSfsUrl, build_dry_run_report, build_empty_execute_report,
    parse_postgres_url, resolve_batch_size, resolve_concurrency, resolve_destination_url_prefix,
    resolve_sfs_url, resolve_uuids_file, run_cleanup_execute, validate_ambient_environment,
    validate_internal_auth_key, validate_process_overrides,
};
use crate::inbound::{Cli, ConfirmationTarget, confirm_execute, write_report};
use crate::outbound::{
    HttpSfsDeleter, PgMappingStore, RawEnvConfig, stream_uuids_from_file,
    validate_and_count_uuids_file,
};

struct CliIo<R, W, E> {
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
    input: R,
    stdout: W,
    diagnostics: E,
}

struct ExecuteTargets {
    postgres: ValidatedPostgresTarget,
    internal_auth_key: ValidatedInternalAuthKey,
}

struct ResolvedConfig {
    environment: Environment,
    mode: Mode,
    database_display: Option<String>,
    execute_targets: Option<ExecuteTargets>,
    sfs_url: ValidatedSfsUrl,
    destination_url_prefix: ValidatedDestinationUrlPrefix,
    uuids_file: PathBuf,
    batch_size: BatchSize,
    concurrency: NonZeroUsize,
}

enum StartupDecision {
    Ready(Box<ResolvedConfig>),
    Refused(TargetRefusal),
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    outbound::subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("cleanup_unused_sfs failed: {error}");
            Outcome::OperationalFailure.into()
        }
    }
}

async fn run(cli: Cli) -> Result<Outcome, Report> {
    let stdin_is_terminal = io::stdin().is_terminal();
    let stderr_is_terminal = io::stderr().is_terminal();

    let resolved = match resolve_startup_config(&cli, stdin_is_terminal, stderr_is_terminal)? {
        StartupDecision::Ready(config) => config,
        StartupDecision::Refused(refusal) => {
            eprintln!("Refused: {refusal}");
            return Ok(Outcome::Refused);
        }
    };

    // Pass 1: stream-validate every non-empty line in the UUIDs file before
    // prompting, connecting to Postgres/SFS, or issuing any deletes.
    let total_uuids = validate_and_count_uuids_file(&resolved.uuids_file)?;

    let request = CleanupRequest {
        environment: resolved.environment,
        database: resolved.database_display.clone(),
        sfs_url: resolved.sfs_url.as_str().to_owned(),
        destination_url_prefix: resolved.destination_url_prefix.as_str().to_owned(),
        uuids_file: resolved.uuids_file.display().to_string(),
        batch_size: resolved.batch_size,
        concurrency: resolved.concurrency,
        total_uuids,
    };

    match resolved.mode {
        Mode::DryRun => {
            tracing::info!(
                environment = %request.environment,
                mode = "dry-run",
                sfs_url = %request.sfs_url,
                destination_url_prefix = %request.destination_url_prefix,
                uuids_file = %request.uuids_file,
                total_uuids = request.total_uuids,
                batch_size = request.batch_size.get(),
                concurrency = request.concurrency.get(),
                "validated UUIDs file for dry-run preview"
            );

            let report = build_dry_run_report(request);
            write_report(io::stdout(), cli.json, &report)?;
            Ok(report.outcome())
        }
        Mode::Execute => {
            let execute_targets = resolved
                .execute_targets
                .ok_or_else(|| report!("missing validated execute targets"))?;

            if total_uuids == 0 {
                tracing::info!(
                    environment = %request.environment,
                    uuids_file = %request.uuids_file,
                    "no UUIDs to delete"
                );
                let report = build_empty_execute_report(request);
                write_report(io::stdout(), cli.json, &report)?;
                return Ok(report.outcome());
            }

            // Confirm interactive destructive writes BEFORE opening DB or SFS clients.
            if cli.needs_confirmation() {
                let target = ConfirmationTarget {
                    environment: resolved.environment,
                    database: &execute_targets.postgres.sanitized_display(),
                    sfs_url: resolved.sfs_url.as_str(),
                    destination_url_prefix: resolved.destination_url_prefix.as_str(),
                    uuids_file: &request.uuids_file,
                    uuid_count: total_uuids,
                };
                let approved = confirm_execute(BufReader::new(io::stdin()), io::stderr(), &target)
                    .map_err(|err| report!("failed to read confirmation input: {err}"))?;

                if !approved {
                    eprintln!("Refused: {}", TargetRefusal::ConfirmationDeclined);
                    return Ok(Outcome::Refused);
                }
            }

            let sfs = HttpSfsDeleter::new(&resolved.sfs_url, &execute_targets.internal_auth_key)?;
            let mappings =
                PgMappingStore::connect(&execute_targets.postgres, resolved.concurrency).await?;
            let uuid_stream = stream_uuids_from_file(&resolved.uuids_file)?;

            let mut cli_io = CliIo {
                stdin_is_terminal,
                stderr_is_terminal,
                input: BufReader::new(io::stdin()),
                stdout: io::stdout(),
                diagnostics: io::stderr(),
            };

            run_execute_with_io(
                &cli,
                request,
                &sfs,
                &mappings,
                uuid_stream,
                false,
                &mut cli_io,
            )
            .await
        }
    }
}

fn resolve_startup_config(
    cli: &Cli,
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
) -> Result<StartupDecision, Report> {
    let environment = Environment::from(cli.env);
    let mode = cli.mode();

    if let Err(refusal) = validate_process_overrides(std::env::vars_os().map(|(key, _)| key)) {
        return Ok(StartupDecision::Refused(refusal));
    }

    let raw_env = match RawEnvConfig::load_from_env() {
        Ok(env) => env,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    if let Err(refusal) = validate_ambient_environment(environment, raw_env.environment.as_deref())
    {
        return Ok(StartupDecision::Refused(refusal));
    }

    let sfs_url = match resolve_sfs_url(
        environment,
        cli.sfs_url.as_deref(),
        raw_env.sfs_url.as_deref(),
        raw_env.override_sfs_url.as_deref(),
    ) {
        Ok(url) => url,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let destination_url_prefix = match resolve_destination_url_prefix(
        environment,
        &sfs_url,
        cli.destination_url_prefix.as_deref(),
        raw_env.destination_url_prefix.as_deref(),
    ) {
        Ok(prefix) => prefix,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let postgres = match raw_env.database_url.as_deref() {
        Some(raw_db_url) => match parse_postgres_url(environment, raw_db_url) {
            Ok(target) => Some(target),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let internal_auth_key = match raw_env.internal_auth_key.as_deref() {
        Some(raw_key) => match validate_internal_auth_key(raw_key) {
            Ok(key) => Some(key),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    if !cli.can_confirm(stdin_is_terminal, stderr_is_terminal) {
        return Ok(StartupDecision::Refused(
            TargetRefusal::NonTtyExecuteRequiresYes,
        ));
    }

    let database_display = postgres
        .as_ref()
        .map(ValidatedPostgresTarget::sanitized_display);

    let execute_targets = match mode {
        Mode::DryRun => None,
        Mode::Execute => {
            let postgres = postgres
                .ok_or_else(|| Report::new(ConfigError::MissingDatabaseUrl).into_dynamic())?;
            let internal_auth_key = internal_auth_key
                .ok_or_else(|| Report::new(ConfigError::MissingInternalAuthKey).into_dynamic())?;
            Some(ExecuteTargets {
                postgres,
                internal_auth_key,
            })
        }
    };

    let uuids_file = resolve_uuids_file(
        cli.uuids_file.as_deref(),
        raw_env.unused_uuids_file.as_deref(),
    )
    .map_err(Report::new)?;
    let batch_size = resolve_batch_size(cli.batch_size, raw_env.bulk_batch_size.as_deref())
        .map_err(Report::new)?;
    let concurrency = resolve_concurrency(cli.concurrency, raw_env.bulk_concurrency.as_deref())
        .map_err(Report::new)?;

    Ok(StartupDecision::Ready(Box::new(ResolvedConfig {
        environment,
        mode,
        database_display,
        execute_targets,
        sfs_url,
        destination_url_prefix,
        uuids_file,
        batch_size,
        concurrency,
    })))
}

async fn run_execute_with_io<S, M, St, R, W, E>(
    cli: &Cli,
    request: CleanupRequest,
    sfs: &S,
    mappings: &M,
    uuid_stream: St,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: SfsDeleter,
    M: MappingStore,
    St: Stream<Item = Result<Uuid, Report>>,
    R: BufRead,
    W: Write,
    E: Write + Send,
{
    if prompt_before_run {
        if !cli.can_confirm(cli_io.stdin_is_terminal, cli_io.stderr_is_terminal) {
            writeln!(
                cli_io.diagnostics,
                "Refused: {}",
                TargetRefusal::NonTtyExecuteRequiresYes
            )
            .map_err(|err| report!("failed to write diagnostics: {err}"))?;
            cli_io
                .diagnostics
                .flush()
                .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
            return Ok(Outcome::Refused);
        }

        if cli.needs_confirmation() {
            let target = ConfirmationTarget {
                environment: request.environment,
                database: request.database.as_deref().unwrap_or("(not configured)"),
                sfs_url: &request.sfs_url,
                destination_url_prefix: &request.destination_url_prefix,
                uuids_file: &request.uuids_file,
                uuid_count: request.total_uuids,
            };
            let approved = confirm_execute(&mut cli_io.input, &mut cli_io.diagnostics, &target)
                .map_err(|err| report!("failed to read confirmation input: {err}"))?;

            if !approved {
                writeln!(
                    cli_io.diagnostics,
                    "Refused: {}",
                    TargetRefusal::ConfirmationDeclined
                )
                .map_err(|err| report!("failed to write diagnostics: {err}"))?;
                cli_io
                    .diagnostics
                    .flush()
                    .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
                return Ok(Outcome::Refused);
            }
        }
    }

    tracing::info!(
        environment = %request.environment,
        database = request.database.as_deref().unwrap_or("(not configured)"),
        sfs_url = %request.sfs_url,
        destination_url_prefix = %request.destination_url_prefix,
        uuids_file = %request.uuids_file,
        total_uuids = request.total_uuids,
        batch_size = request.batch_size.get(),
        concurrency = request.concurrency.get(),
        "starting unused SFS cleanup"
    );

    let diagnostics = Mutex::new(&mut cli_io.diagnostics);
    let report = run_cleanup_execute(sfs, mappings, request, uuid_stream, |progress| {
        if let Ok(mut guard) = diagnostics.lock() {
            log_progress(&mut *guard, progress);
        }
    })
    .await;

    tracing::info!(
        environment = %report.environment,
        total_uuids = report.total_uuids,
        processed = report.processed,
        sfs_deleted = report.sfs_deleted,
        sfs_already_deleted = report.sfs_already_deleted,
        sfs_failed = report.sfs_failed,
        db_deleted = report.db_deleted,
        db_failed = report.db_failed,
        read_errors = report.read_errors,
        "finished unused SFS cleanup"
    );

    write_report(&mut cli_io.stdout, cli.json, &report)?;
    Ok(report.outcome())
}

fn log_progress(diagnostics: &mut impl Write, progress: CleanupProgress) {
    let _ = writeln!(
        diagnostics,
        "Progress: {}/{} processed (SFS: {} deleted, {} already deleted, {} failed)",
        progress.processed,
        progress.total,
        progress.sfs_deleted,
        progress.sfs_already_deleted,
        progress.sfs_failed
    );
    let _ = diagnostics.flush();
}
