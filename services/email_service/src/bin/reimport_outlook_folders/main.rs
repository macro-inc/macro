//! Operator CLI for restarting Outlook folder delta rounds at the current reader revision.
//!
//! Procedure: `docs/runbooks/outlook-folder-reimport.md`.

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, BufReader, IsTerminal as _, Write};
use std::process::ExitCode;

use clap::Parser as _;
use email_core::mailbox::reimport::ReimportMode;
use macro_env::Environment;
use rootcause::{Report, report};
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{
    Concurrency, ConfigError, LinkSelection, LinkSelectionError, Outcome, OutlookReimportRunner,
    ReimportRequest, TargetRefusal, ValidatedPostgresTarget, execute_reimport, parse_postgres_url,
    resolve_concurrency, resolve_link_selection, validate_ambient_environment,
    validate_process_overrides,
};
use crate::inbound::{Cli, confirm_execute, write_report};
use crate::outbound::{PgOutlookReimportRunner, RawEnvConfig};

struct CliIo<R, W, E> {
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
    input: R,
    stdout: W,
    diagnostics: E,
}

struct ResolvedConfig {
    environment: Environment,
    mode: ReimportMode,
    postgres: ValidatedPostgresTarget,
    selection: LinkSelection,
    concurrency: Concurrency,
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
            write_stderr_line(&format!(
                "reimport_outlook_folders failed: {}",
                error.format_current_context()
            ));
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
            write_stderr_line(&format!("Refused: {refusal}"));
            return Ok(Outcome::Refused);
        }
    };

    // Confirm interactive writes before opening the live database pool.
    if resolved.mode == ReimportMode::Apply && cli.needs_confirmation() {
        let approved = confirm_execute(
            BufReader::new(io::stdin()),
            io::stderr(),
            resolved.environment,
            &resolved.postgres.sanitized_display(),
            &resolved.selection,
            resolved.concurrency,
        )
        .map_err(|err| report!("failed to read confirmation input: {err}"))?;

        if !approved {
            write_stderr_line(&format!("Refused: {}", TargetRefusal::ConfirmationDeclined));
            return Ok(Outcome::Refused);
        }
    }

    let runner =
        PgOutlookReimportRunner::connect(&resolved.postgres, resolved.concurrency, resolved.mode)
            .await?;

    let request = ReimportRequest {
        environment: resolved.environment,
        mode: resolved.mode,
        database: resolved.postgres.sanitized_display(),
        concurrency: resolved.concurrency,
    };

    // Do not hold stdio locks across `.await` points or tracing calls.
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
        resolved.selection,
        &runner,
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

    let selection = match resolve_link_selection(
        &cli.link_ids,
        cli.all_links,
        raw_env.link_ids.as_deref(),
        raw_env.all_links.as_deref(),
        mode,
    ) {
        Ok(selection) => selection,
        Err(LinkSelectionError::Refusal(refusal)) => return Ok(StartupDecision::Refused(refusal)),
        Err(LinkSelectionError::Config(err)) => return Err(Report::new(err).into_dynamic()),
    };

    let concurrency = resolve_concurrency(cli.concurrency, raw_env.concurrency.as_deref())
        .map_err(|err| Report::new(err).into_dynamic())?;

    if !cli.can_confirm(stdin_is_terminal, stderr_is_terminal) {
        return Ok(StartupDecision::Refused(
            TargetRefusal::NonTtyExecuteRequiresYes,
        ));
    }

    let raw_database_url = match raw_env.database_url.as_deref() {
        Some(url) => url,
        None => return Err(Report::new(ConfigError::MissingDatabaseUrl).into_dynamic()),
    };

    let postgres = match parse_postgres_url(environment, raw_database_url) {
        Ok(target) => target,
        Err(refusal) => return Ok(StartupDecision::Refused(refusal)),
    };

    Ok(StartupDecision::Ready(Box::new(ResolvedConfig {
        environment,
        mode,
        postgres,
        selection,
        concurrency,
    })))
}

async fn run_with_io<S, R, W, E>(
    cli: &Cli,
    request: ReimportRequest,
    selection: LinkSelection,
    runner: &S,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: OutlookReimportRunner,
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

        if request.mode == ReimportMode::Apply && cli.needs_confirmation() {
            let approved = confirm_execute(
                &mut cli_io.input,
                &mut cli_io.diagnostics,
                request.environment,
                &request.database,
                &selection,
                request.concurrency,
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

    let report = execute_reimport(runner, request, selection).await?;
    write_report(&mut cli_io.stdout, cli.json, &report)?;

    if !report.failures.is_empty() {
        let failed_ids = report
            .failures
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            cli_io.diagnostics,
            "{} links failed ({failed_ids}); rerun with --link-id to retry them",
            report.failures.len()
        )
        .map_err(|err| report!("failed to write diagnostics: {err}"))?;
        cli_io
            .diagnostics
            .flush()
            .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
    }

    Ok(report.outcome())
}

fn write_stderr_line(message: &str) {
    let mut stderr = io::stderr();
    let _ = writeln!(stderr, "{message}");
    let _ = stderr.flush();
}
