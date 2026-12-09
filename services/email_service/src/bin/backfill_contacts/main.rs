//! Operator CLI for backfilling sent-email contacts into contacts_service.

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, BufReader, IsTerminal as _, Write};
use std::process::ExitCode;

use clap::Parser as _;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{
    BackfillExecution, BackfillItemStatus, BackfillProgress, BackfillRequest,
    ContactsBackfillPublisher, ContactsBackfillStore, Mode, NoPublisher, Outcome, TargetRefusal,
    ValidatedContactsQueue, ValidatedLocalAwsEndpoint, ValidatedPostgresTarget,
    ValidatedPosthogConfig, parse_postgres_url, resolve_contacts_queue, resolve_local_aws_endpoint,
    resolve_macro_ids, run_backfill, validate_ambient_environment, validate_posthog_config,
    validate_process_overrides,
};
use crate::inbound::{Cli, confirm_execute, write_report};
use crate::outbound::{PgContactsBackfillStore, RawEnvConfig, SqsContactsBackfillPublisher};

struct CliIo<R, W, E> {
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
    input: R,
    stdout: W,
    diagnostics: E,
}

struct ResolvedConfig {
    environment: Environment,
    mode: Mode,
    postgres: ValidatedPostgresTarget,
    contacts_queue: ValidatedContactsQueue,
    local_aws_endpoint: Option<ValidatedLocalAwsEndpoint>,
    posthog: ValidatedPosthogConfig,
    macro_ids: Vec<MacroUserIdStr<'static>>,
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
            eprintln!("backfill_contacts failed: {error}");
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

    // Confirm interactive writes before opening database or AWS connections.
    if resolved.mode == Mode::Execute && cli.needs_confirmation() {
        let approved = confirm_execute(
            BufReader::new(io::stdin()),
            io::stderr(),
            resolved.environment,
            &resolved.postgres.sanitized_display(),
            resolved.contacts_queue.as_str(),
            resolved.macro_ids.len(),
        )
        .map_err(|err| report!("failed to read confirmation input: {err}"))?;

        if !approved {
            eprintln!("Refused: {}", TargetRefusal::ConfirmationDeclined);
            return Ok(Outcome::Refused);
        }
    }

    let store = PgContactsBackfillStore::connect(&resolved.postgres).await?;

    let request = BackfillRequest {
        environment: resolved.environment,
        database: resolved.postgres.sanitized_display(),
        contacts_queue: resolved.contacts_queue.as_str().to_owned(),
    };

    // Do not hold stdio locks across `.await` points or tracing calls.
    let mut cli_io = CliIo {
        stdin_is_terminal,
        stderr_is_terminal,
        input: BufReader::new(io::stdin()),
        stdout: io::stdout(),
        diagnostics: io::stderr(),
    };

    match resolved.mode {
        Mode::DryRun => {
            run_with_io(
                &cli,
                &request,
                &resolved.macro_ids,
                &store,
                BackfillExecution::<NoPublisher>::DryRun,
                false,
                &mut cli_io,
            )
            .await
        }
        Mode::Execute => {
            let publisher = SqsContactsBackfillPublisher::connect(
                resolved.environment,
                &resolved.contacts_queue,
                resolved.local_aws_endpoint.as_ref(),
                &resolved.posthog,
            )
            .await?;

            run_with_io(
                &cli,
                &request,
                &resolved.macro_ids,
                &store,
                BackfillExecution::Execute(&publisher),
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

    if let Err(refusal) =
        validate_process_overrides(environment, std::env::vars_os().map(|(key, _)| key))
    {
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

    if !cli.can_confirm(stdin_is_terminal, stderr_is_terminal) {
        return Ok(StartupDecision::Refused(
            TargetRefusal::NonTtyExecuteRequiresYes,
        ));
    }

    let contacts_queue = match resolve_contacts_queue(
        environment,
        cli.contacts_queue.as_deref(),
        raw_env.contacts_queue.as_deref(),
        raw_env.override_contacts_queue.as_deref(),
    ) {
        Ok(queue) => queue,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let local_aws_endpoint = match resolve_local_aws_endpoint(
        environment,
        mode,
        &contacts_queue,
        raw_env.local_aws_url.as_deref(),
        raw_env.aws_endpoint_url.as_deref(),
        raw_env.aws_endpoint_url_sqs.as_deref(),
    ) {
        Ok(endpoint) => endpoint,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let posthog = match validate_posthog_config(
        environment,
        raw_env.posthog_api_key.as_deref(),
        raw_env.posthog_host.as_deref(),
    ) {
        Ok(config) => config,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let raw_database_url = match raw_env.database_url.as_deref() {
        Some(url) => url,
        None => {
            return Err(Report::new(crate::core::ConfigError::MissingDatabaseUrl).into_dynamic());
        }
    };

    let postgres = match parse_postgres_url(environment, raw_database_url) {
        Ok(target) => target,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    let macro_ids =
        resolve_macro_ids(&cli.macro_ids, raw_env.macro_ids.as_deref()).map_err(Report::new)?;

    Ok(StartupDecision::Ready(Box::new(ResolvedConfig {
        environment,
        mode,
        postgres,
        contacts_queue,
        local_aws_endpoint,
        posthog,
        macro_ids,
    })))
}

async fn run_with_io<S, P, R, W, E>(
    cli: &Cli,
    request: &BackfillRequest,
    macro_ids: &[MacroUserIdStr<'static>],
    store: &S,
    execution: BackfillExecution<'_, P>,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: ContactsBackfillStore,
    P: ContactsBackfillPublisher,
    R: BufRead,
    W: Write,
    E: Write,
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

        if execution.mode() == Mode::Execute && cli.needs_confirmation() {
            let approved = confirm_execute(
                &mut cli_io.input,
                &mut cli_io.diagnostics,
                request.environment,
                &request.database,
                &request.contacts_queue,
                macro_ids.len(),
            )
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
        mode = ?execution.mode(),
        database = %request.database,
        contacts_queue = %request.contacts_queue,
        macro_id_count = macro_ids.len(),
        "starting contacts backfill"
    );

    let report = run_backfill(store, execution, request.clone(), macro_ids, |progress| {
        log_progress(&mut cli_io.diagnostics, progress)
    })
    .await;

    tracing::info!(
        environment = %report.environment,
        mode = ?report.mode,
        total_requested = report.total_requested,
        succeeded = report.succeeded,
        missing_links = report.missing_links,
        failed = report.failed,
        contacts_discovered = report.contacts_discovered,
        contacts_published = report.contacts_published,
        "finished contacts backfill"
    );

    write_report(&mut cli_io.stdout, cli.json, &report)?;
    Ok(report.outcome())
}

fn log_progress(diagnostics: &mut impl Write, progress: BackfillProgress) {
    let status = match progress.status {
        BackfillItemStatus::DryRunReady => "dry-run-ready",
        BackfillItemStatus::Published => "published",
        BackfillItemStatus::NoContacts => "no-contacts",
        BackfillItemStatus::MissingLink => "missing-link",
        BackfillItemStatus::Failed => "failed",
    };
    let link_id = progress
        .link_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "-".to_owned());

    let _ = writeln!(
        diagnostics,
        "[{}/{}] link_id={link_id} status={status} discovered={} published={}",
        progress.index, progress.total, progress.contacts_discovered, progress.contacts_published
    );
    let _ = diagnostics.flush();
}
