//! Operator CLI for comparing `public.email_sfs_mappings` UUIDs against a file of
//! used Static File Service (SFS) UUIDs to find unused orphans.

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
    ConfigError, ExtractionConcurrency, FindUnusedSfsRequest, MappingCatalogStore, Outcome,
    TargetRefusal, UnusedArtifactStore, ValidatedPostgresTarget, parse_postgres_url,
    resolve_all_mappings_file, resolve_extraction_concurrency, resolve_unused_uuids_file,
    resolve_used_uuids_file, run_find_unused_sfs, validate_ambient_environment,
    validate_distinct_paths, validate_process_overrides,
};
use crate::inbound::{Cli, OverwriteConfirmationTarget, confirm_overwrite, write_report};
use crate::outbound::{
    FsUnusedArtifactStore, PgMappingCatalogStore, RawEnvConfig, validate_artifact_paths_preflight,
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
    postgres: Option<ValidatedPostgresTarget>,
    used_uuids_file: PathBuf,
    all_mappings_file: PathBuf,
    unused_uuids_file: PathBuf,
    extraction_concurrency: ExtractionConcurrency,
    overwrite: bool,
    cache_exists: bool,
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
            let _ = writeln!(stderr, "find_unused_sfs_ids failed: {error}");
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

    let database = resolved
        .postgres
        .as_ref()
        .map(ValidatedPostgresTarget::sanitized_display);

    // Confirm replacing an existing output file BEFORE touching the database or writing files.
    if cli.needs_overwrite_confirmation(resolved.replacing_existing_output) {
        let target = OverwriteConfirmationTarget {
            environment: resolved.environment,
            database: database.as_deref(),
            cache_reused: resolved.cache_exists,
            used_uuids_file: &resolved.used_uuids_file,
            all_mappings_file: &resolved.all_mappings_file,
            unused_uuids_file: &resolved.unused_uuids_file,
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

    let catalog_store = PgMappingCatalogStore::new(resolved.postgres);
    let artifact_store = FsUnusedArtifactStore::new(
        resolved.used_uuids_file.clone(),
        resolved.all_mappings_file.clone(),
        resolved.unused_uuids_file.clone(),
    );

    let request = FindUnusedSfsRequest {
        environment: resolved.environment,
        database,
        used_uuids_file: resolved.used_uuids_file,
        all_mappings_file: resolved.all_mappings_file,
        unused_uuids_file: resolved.unused_uuids_file,
        extraction_concurrency: resolved.extraction_concurrency,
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
        &catalog_store,
        &artifact_store,
        resolved.cache_exists,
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

    // Always validate DATABASE_URL strictly against --env whenever it is set, even if
    // --all-mappings-file cache will be reused.
    let postgres = match raw_env.database_url.as_deref() {
        Some(raw_db_url) => match parse_postgres_url(environment, raw_db_url) {
            Ok(target) => Some(target),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    let used_uuids_file = resolve_used_uuids_file(
        cli.used_uuids_file.as_deref(),
        raw_env.used_uuids_file.as_deref(),
    )
    .map_err(Report::new)?;
    let all_mappings_file = resolve_all_mappings_file(
        cli.all_mappings_file.as_deref(),
        raw_env.all_mappings_file.as_deref(),
    )
    .map_err(Report::new)?;
    let unused_uuids_file = resolve_unused_uuids_file(
        cli.unused_uuids_file.as_deref(),
        raw_env.unused_uuids_file.as_deref(),
    )
    .map_err(Report::new)?;

    if let Err(refusal) =
        validate_distinct_paths(&used_uuids_file, &all_mappings_file, &unused_uuids_file)
    {
        return Ok(StartupDecision::Refused(refusal));
    }

    let preflight = match validate_artifact_paths_preflight(
        &used_uuids_file,
        &all_mappings_file,
        &unused_uuids_file,
        cli.overwrite,
    )? {
        Ok(state) => state,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    if !cli.can_confirm_overwrite(
        preflight.replacing_existing_output,
        stdin_is_terminal,
        stderr_is_terminal,
    ) {
        return Ok(StartupDecision::Refused(
            TargetRefusal::NonTtyOverwriteRequiresYes,
        ));
    }

    let extraction_concurrency = resolve_extraction_concurrency(
        cli.extraction_concurrency,
        raw_env.extraction_concurrency.as_deref(),
    )
    .map_err(Report::new)?;

    if !preflight.used_uuids_exists {
        return Err(Report::new(ConfigError::MissingUsedUuidsFile).into_dynamic());
    }

    if !preflight.cache_exists && postgres.is_none() {
        return Err(Report::new(ConfigError::MissingDatabaseUrl).into_dynamic());
    }

    Ok(StartupDecision::Ready(Box::new(ResolvedConfig {
        environment,
        postgres,
        used_uuids_file,
        all_mappings_file,
        unused_uuids_file,
        extraction_concurrency,
        overwrite: cli.overwrite,
        cache_exists: preflight.cache_exists,
        replacing_existing_output: preflight.replacing_existing_output,
    })))
}

async fn run_with_io<C, A, R, W, E>(
    cli: &Cli,
    request: FindUnusedSfsRequest,
    catalog_store: &C,
    artifact_store: &A,
    cache_exists: bool,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    C: MappingCatalogStore,
    A: UnusedArtifactStore,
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
                database: request.database.as_deref(),
                cache_reused: cache_exists,
                used_uuids_file: &request.used_uuids_file,
                all_mappings_file: &request.all_mappings_file,
                unused_uuids_file: &request.unused_uuids_file,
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
        database = request.database.as_deref().unwrap_or("not-connected"),
        extraction_concurrency = request.extraction_concurrency.get(),
        overwrite = request.overwrite,
        cache_exists,
        "starting find_unused_sfs_ids"
    );

    let report = run_find_unused_sfs(catalog_store, artifact_store, request).await?;

    tracing::info!(
        environment = %report.environment,
        cache_reused = report.cache_reused,
        total_used_uuids = report.total_used_uuids,
        total_mapping_uuids = report.total_mapping_uuids,
        unused_uuids = report.unused_uuids,
        "finished find_unused_sfs_ids"
    );

    write_report(&mut cli_io.stdout, cli.json, &report)?;
    Ok(Outcome::Success)
}
