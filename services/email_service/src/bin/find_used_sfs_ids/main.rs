//! Operator CLI for scanning `public.email_messages.body_html_sanitized` to find
//! Static File Service (SFS) UUIDs referenced in email message bodies.

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, BufReader, IsTerminal as _, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser as _;
use macro_env::Environment;
use rootcause::{Report, report};
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{
    ConfigError, FetchBatchSize, FindUsedSfsRequest, MessageScanStore, Outcome, PrefetchBatches,
    ProgressBatchSize, ScanArtifactStore, ScanProgress, TargetRefusal, ValidatedPostgresTarget,
    ValidatedSfsDomain, derive_processed_file_path, parse_postgres_url, resolve_fetch_batch_size,
    resolve_message_ids_file, resolve_prefetch_batches, resolve_progress_batch_size,
    resolve_sfs_domain, resolve_used_uuids_file, run_find_used_sfs, validate_ambient_environment,
    validate_distinct_paths, validate_process_overrides,
};
use crate::inbound::{Cli, OverwriteConfirmationTarget, confirm_overwrite, write_report};
use crate::outbound::{
    FsScanArtifactStore, PgMessageScanStore, RawEnvConfig, validate_output_paths_preflight,
};

struct CliIo<R, W, E> {
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
    input: R,
    stdout: W,
    diagnostics: E,
}

struct ResolvedConfig {
    environment: Environment,
    postgres: ValidatedPostgresTarget,
    sfs_domain: ValidatedSfsDomain,
    message_ids_file: PathBuf,
    used_uuids_file: PathBuf,
    processed_file: PathBuf,
    fetch_batch_size: FetchBatchSize,
    progress_batch_size: ProgressBatchSize,
    prefetch_batches: PrefetchBatches,
    overwrite: bool,
    replacing_existing_output: bool,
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
            let mut stderr = io::stderr();
            let _ = writeln!(stderr, "find_used_sfs_ids failed: {error}");
            let _ = stderr.flush();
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
            let mut stderr = io::stderr();
            let _ = writeln!(stderr, "Refused: {refusal}");
            let _ = stderr.flush();
            return Ok(Outcome::Refused);
        }
    };

    let database = resolved.postgres.sanitized_display();

    // Confirm replacing an existing output file BEFORE opening a live PostgreSQL pool.
    if cli.needs_overwrite_confirmation(resolved.replacing_existing_output) {
        let target = OverwriteConfirmationTarget {
            environment: resolved.environment,
            database: &database,
            sfs_domain: resolved.sfs_domain.as_str(),
            used_uuids_file: &resolved.used_uuids_file,
            processed_file: &resolved.processed_file,
        };
        let approved = confirm_overwrite(BufReader::new(io::stdin()), io::stderr(), &target)
            .map_err(|err| report!("failed to read confirmation input: {err}"))?;

        if !approved {
            let mut stderr = io::stderr();
            let _ = writeln!(stderr, "Refused: {}", TargetRefusal::ConfirmationDeclined);
            let _ = stderr.flush();
            return Ok(Outcome::Refused);
        }
    }

    let db_store =
        PgMessageScanStore::connect(&resolved.postgres, resolved.prefetch_batches).await?;
    let artifact_store = FsScanArtifactStore::new(
        resolved.message_ids_file.clone(),
        resolved.used_uuids_file.clone(),
        resolved.processed_file.clone(),
    );

    let request = FindUsedSfsRequest {
        environment: resolved.environment,
        database,
        sfs_domain: resolved.sfs_domain,
        message_ids_file: resolved.message_ids_file,
        used_uuids_file: resolved.used_uuids_file,
        processed_file: resolved.processed_file,
        fetch_batch_size: resolved.fetch_batch_size,
        progress_batch_size: resolved.progress_batch_size,
        prefetch_batches: resolved.prefetch_batches,
        overwrite: resolved.overwrite,
        replacing_existing_output: resolved.replacing_existing_output,
    };

    let mut cli_io = CliIo {
        stdin_is_terminal,
        stderr_is_terminal,
        input: BufReader::new(io::stdin()),
        stdout: io::stdout(),
        diagnostics: io::stderr(),
    };

    run_with_io(
        &cli,
        request,
        &db_store,
        &artifact_store,
        false,
        &mut cli_io,
    )
    .await
}

fn resolve_startup_config(
    cli: &Cli,
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
) -> Result<StartupDecision, Report> {
    let environment = Environment::from(cli.env);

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

    let postgres = match raw_env.database_url.as_deref() {
        Some(raw_db_url) => match parse_postgres_url(environment, raw_db_url) {
            Ok(target) => Some(target),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let sfs_domain = match resolve_sfs_domain(
        environment,
        cli.sfs_domain.as_deref(),
        raw_env.sfs_domain.as_deref(),
    ) {
        Ok(domain) => domain,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let message_ids_file = resolve_message_ids_file(
        cli.message_ids_file.as_deref(),
        raw_env.message_ids_file.as_deref(),
    )
    .map_err(Report::new)?;
    let used_uuids_file = resolve_used_uuids_file(
        cli.used_uuids_file.as_deref(),
        raw_env.used_uuids_file.as_deref(),
    )
    .map_err(Report::new)?;
    let processed_file = derive_processed_file_path(&message_ids_file);

    if let Err(refusal) =
        validate_distinct_paths(&message_ids_file, &used_uuids_file, &processed_file)
    {
        return Ok(StartupDecision::Refused(refusal));
    }

    let replacing_existing_output = match validate_output_paths_preflight(
        &message_ids_file,
        &used_uuids_file,
        &processed_file,
        cli.overwrite,
    )? {
        Ok(existing) => existing,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    if !cli.can_confirm_overwrite(
        replacing_existing_output,
        stdin_is_terminal,
        stderr_is_terminal,
    ) {
        return Ok(StartupDecision::Refused(
            TargetRefusal::NonTtyOverwriteRequiresYes,
        ));
    }

    let postgres =
        postgres.ok_or_else(|| Report::new(ConfigError::MissingDatabaseUrl).into_dynamic())?;
    let fetch_batch_size =
        resolve_fetch_batch_size(cli.fetch_batch_size, raw_env.fetch_batch_size.as_deref())
            .map_err(Report::new)?;
    let progress_batch_size = resolve_progress_batch_size(
        cli.progress_batch_size,
        raw_env.progress_batch_size.as_deref(),
    )
    .map_err(Report::new)?;
    let prefetch_batches =
        resolve_prefetch_batches(cli.prefetch_batches, raw_env.prefetch_batches.as_deref())
            .map_err(Report::new)?;

    Ok(StartupDecision::Ready(Box::new(ResolvedConfig {
        environment,
        postgres,
        sfs_domain,
        message_ids_file,
        used_uuids_file,
        processed_file,
        fetch_batch_size,
        progress_batch_size,
        prefetch_batches,
        overwrite: cli.overwrite,
        replacing_existing_output,
    })))
}

async fn run_with_io<M, A, R, W, E>(
    cli: &Cli,
    request: FindUsedSfsRequest,
    db_store: &M,
    artifact_store: &A,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    M: MessageScanStore,
    A: ScanArtifactStore,
    R: BufRead,
    W: Write,
    E: Write,
{
    if prompt_before_run {
        if !cli.can_confirm_overwrite(
            request.replacing_existing_output,
            cli_io.stdin_is_terminal,
            cli_io.stderr_is_terminal,
        ) {
            writeln!(
                cli_io.diagnostics,
                "Refused: {}",
                TargetRefusal::NonTtyOverwriteRequiresYes
            )
            .map_err(|err| report!("failed to write diagnostics: {err}"))?;
            cli_io
                .diagnostics
                .flush()
                .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
            return Ok(Outcome::Refused);
        }

        if cli.needs_overwrite_confirmation(request.replacing_existing_output) {
            let target = OverwriteConfirmationTarget {
                environment: request.environment,
                database: &request.database,
                sfs_domain: request.sfs_domain.as_str(),
                used_uuids_file: &request.used_uuids_file,
                processed_file: &request.processed_file,
            };
            let approved = confirm_overwrite(&mut cli_io.input, &mut cli_io.diagnostics, &target)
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
        database = %request.database,
        sfs_domain = %request.sfs_domain,
        fetch_batch_size = request.fetch_batch_size.get(),
        progress_batch_size = request.progress_batch_size.get(),
        prefetch_batches = request.prefetch_batches.get(),
        overwrite = request.overwrite,
        "starting find_used_sfs_ids"
    );

    let report = run_find_used_sfs(db_store, artifact_store, request, |progress| {
        log_progress(&mut cli_io.diagnostics, progress);
    })
    .await?;

    tracing::info!(
        environment = %report.environment,
        total_message_ids = report.total_message_ids,
        previously_processed = report.previously_processed,
        messages_processed = report.messages_processed,
        new_uuids_found = report.new_uuids_found,
        total_unique_uuids = report.total_unique_uuids,
        "finished find_used_sfs_ids"
    );

    write_report(&mut cli_io.stdout, cli.json, &report)?;
    Ok(Outcome::Success)
}

fn log_progress(diagnostics: &mut impl Write, progress: ScanProgress) {
    let _ = writeln!(
        diagnostics,
        "[Batch {}/{}] Progress: {}/{} messages processed, {} unique UUIDs found ({} new this run, fetch {:.2?})",
        progress.batch_index,
        progress.total_batches,
        progress.messages_processed,
        progress.total_to_process,
        progress.total_unique_uuids,
        progress.new_uuids_this_run,
        progress.fetch_duration,
    );
    let _ = diagnostics.flush();
}
