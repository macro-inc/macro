//! Operator CLI for reversing Static File Service URL mappings in
//! `public.email_messages.body_html_sanitized`.

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, BufReader, IsTerminal as _, Write};
use std::process::ExitCode;

use clap::Parser as _;
use macro_env::Environment;
use rootcause::{Report, report};
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{
    BatchSize, ConfigError, LinkScope, Mode, Outcome, ReverseSfsProgress, ReverseSfsRequest,
    ReverseSfsStore, TargetRefusal, ValidatedPostgresTarget, parse_postgres_url,
    resolve_batch_size, resolve_offset, resolve_scope, run_reverse_sfs,
    validate_ambient_environment, validate_execute_scope_presence, validate_process_overrides,
};
use crate::inbound::{Cli, ConfirmationTarget, confirm_execute, write_report};
use crate::outbound::{PgReverseSfsStore, RawEnvConfig};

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
    scope: LinkScope,
    batch_size: BatchSize,
    offset: usize,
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
            let _ = writeln!(stderr, "reverse_sfs_mappings failed: {error}");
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
    let scope_label = resolved.scope.summary_label();

    // Confirm interactive writes BEFORE opening a live PostgreSQL pool.
    if resolved.mode == Mode::Execute && cli.needs_confirmation() {
        let target = ConfirmationTarget {
            environment: resolved.environment,
            database: &database,
            scope: &scope_label,
            batch_size: resolved.batch_size,
            offset: resolved.offset,
        };
        let approved = confirm_execute(BufReader::new(io::stdin()), io::stderr(), &target)
            .map_err(|err| report!("failed to read confirmation input: {err}"))?;

        if !approved {
            let mut stderr = io::stderr();
            let _ = writeln!(stderr, "Refused: {}", TargetRefusal::ConfirmationDeclined);
            let _ = stderr.flush();
            return Ok(Outcome::Refused);
        }
    }

    let store = PgReverseSfsStore::connect(&resolved.postgres, resolved.mode).await?;

    let request = ReverseSfsRequest {
        environment: resolved.environment,
        mode: resolved.mode,
        database,
        scope: resolved.scope,
        batch_size: resolved.batch_size,
        offset: resolved.offset,
    };

    let mut cli_io = CliIo {
        stdin_is_terminal,
        stderr_is_terminal,
        input: BufReader::new(io::stdin()),
        stdout: io::stdout(),
        diagnostics: io::stderr(),
    };

    run_with_io(&cli, request, &store, false, &mut cli_io).await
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

    let postgres = match raw_env.database_url.as_deref() {
        Some(raw_db_url) => match parse_postgres_url(environment, raw_db_url) {
            Ok(target) => Some(target),
            Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
        },
        None => None,
    };

    if let Err(refusal) = validate_execute_scope_presence(
        mode,
        &cli.link_ids,
        cli.all_links,
        raw_env.link_ids.is_some(),
    ) {
        return Ok(StartupDecision::Refused(refusal));
    }

    if !cli.can_confirm(stdin_is_terminal, stderr_is_terminal) {
        return Ok(StartupDecision::Refused(
            TargetRefusal::NonTtyExecuteRequiresYes,
        ));
    }

    let postgres =
        postgres.ok_or_else(|| Report::new(ConfigError::MissingDatabaseUrl).into_dynamic())?;
    let scope = resolve_scope(&cli.link_ids, cli.all_links, raw_env.link_ids.as_deref())
        .map_err(Report::new)?;
    let batch_size =
        resolve_batch_size(cli.batch_size, raw_env.batch_size.as_deref()).map_err(Report::new)?;
    let offset = resolve_offset(cli.offset, raw_env.offset.as_deref()).map_err(Report::new)?;

    Ok(StartupDecision::Ready(Box::new(ResolvedConfig {
        environment,
        mode,
        postgres,
        scope,
        batch_size,
        offset,
    })))
}

async fn run_with_io<S, R, W, E>(
    cli: &Cli,
    request: ReverseSfsRequest,
    store: &S,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: ReverseSfsStore,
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

        if request.mode == Mode::Execute && cli.needs_confirmation() {
            let scope_label = request.scope.summary_label();
            let target = ConfirmationTarget {
                environment: request.environment,
                database: &request.database,
                scope: &scope_label,
                batch_size: request.batch_size,
                offset: request.offset,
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

    let mode_label = match request.mode {
        Mode::DryRun => "dry-run",
        Mode::Execute => "execute",
    };
    let scope_label = request.scope.summary_label();

    tracing::info!(
        environment = %request.environment,
        mode = mode_label,
        database = %request.database,
        scope = %scope_label,
        batch_size = request.batch_size.get(),
        offset = request.offset,
        "starting reverse_sfs_mappings"
    );

    let report = run_reverse_sfs(store, request, |progress| {
        log_progress(&mut cli_io.diagnostics, progress);
    })
    .await?;

    tracing::info!(
        environment = %report.environment,
        mode = mode_label,
        total_messages = report.total_messages,
        messages_scanned = report.messages_scanned,
        messages_with_sfs_urls = report.messages_with_sfs_urls,
        messages_would_update = report.messages_would_update,
        messages_updated = report.messages_updated,
        urls_reversed = report.urls_reversed,
        urls_not_found = report.urls_not_found,
        "finished reverse_sfs_mappings"
    );

    write_report(&mut cli_io.stdout, cli.json, &report)?;
    Ok(report.outcome())
}

fn log_progress(diagnostics: &mut impl Write, progress: ReverseSfsProgress) {
    let _ = writeln!(
        diagnostics,
        "Progress: {}/{} scanned ({} would update, {} updated, {} URLs reversed, {} not found)",
        progress.messages_scanned,
        progress.total_messages,
        progress.messages_would_update,
        progress.messages_updated,
        progress.urls_reversed,
        progress.urls_not_found,
    );
    let _ = diagnostics.flush();
}
