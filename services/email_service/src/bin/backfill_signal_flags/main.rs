//! Operator CLI for verifying and backfilling the denormalized `email_threads.is_signal` column.
//!
//! For each user, flags every thread that has at least one non-TRASH message matching the
//! importance heuristic (`email_filters` sender overrides, category labels, drafts), excluding
//! Macro's own notification sender domain.
//!
//! Runs in read-only verify mode by default (`default_transaction_read_only=on`) and exits `0`
//! unless `--fail-on-stale` is set and mismatched threads are found. Pass `--execute` with
//! explicit `--macro-id` (or `MACRO_IDS`) or `--all-users` to run `set-true-only`, and add
//! `--full-recompute` to clear stale true flags and recompute per link in one transaction.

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
    BackfillMode, BackfillRequest, Concurrency, ConfigError, Outcome, SignalBackfillStore,
    TargetRefusal, UserSelection, UserSelectionError, ValidatedPostgresTarget, execute_backfill,
    parse_postgres_url, resolve_concurrency, resolve_user_selection, validate_ambient_environment,
    validate_process_overrides,
};
use crate::inbound::{Cli, confirm_execute, write_report};
use crate::outbound::{PgSignalBackfillStore, RawEnvConfig};

struct CliIo<R, W, E> {
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
    input: R,
    stdout: W,
    diagnostics: E,
}

struct ResolvedConfig {
    environment: Environment,
    mode: BackfillMode,
    postgres: ValidatedPostgresTarget,
    selection: UserSelection,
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
                "backfill_signal_flags failed: {}",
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
    if resolved.mode.is_write() && cli.needs_confirmation() {
        let approved = confirm_execute(
            BufReader::new(io::stdin()),
            io::stderr(),
            resolved.environment,
            &resolved.postgres.sanitized_display(),
            resolved.mode,
            &resolved.selection,
            resolved.concurrency,
        )
        .map_err(|err| report!("failed to read confirmation input: {err}"))?;

        if !approved {
            write_stderr_line(&format!("Refused: {}", TargetRefusal::ConfirmationDeclined));
            return Ok(Outcome::Refused);
        }
    }

    let store =
        PgSignalBackfillStore::connect(&resolved.postgres, resolved.concurrency, resolved.mode)
            .await?;

    let request = BackfillRequest {
        environment: resolved.environment,
        mode: resolved.mode,
        database: resolved.postgres.sanitized_display(),
        concurrency: resolved.concurrency,
        fail_on_stale: cli.fail_on_stale,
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
        &store,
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

    let selection = match resolve_user_selection(
        &cli.macro_ids,
        cli.all_users,
        raw_env.macro_ids.as_deref(),
        mode,
    ) {
        Ok(selection) => selection,
        Err(UserSelectionError::Refusal(refusal)) => return Ok(StartupDecision::Refused(refusal)),
        Err(UserSelectionError::Config(err)) => return Err(Report::new(err).into_dynamic()),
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
    request: BackfillRequest,
    selection: UserSelection,
    store: &S,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: SignalBackfillStore,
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

        if request.mode.is_write() && cli.needs_confirmation() {
            let approved = confirm_execute(
                &mut cli_io.input,
                &mut cli_io.diagnostics,
                request.environment,
                &request.database,
                request.mode,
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

    let report = execute_backfill(store, request, selection).await?;
    write_report(&mut cli_io.stdout, cli.json, &report)?;

    if report.failed_users > 0 {
        writeln!(
            cli_io.diagnostics,
            "{} users failed; inspect the stdout report and rerun with --macro-id to retry them",
            report.failed_users
        )
        .map_err(|err| report!("failed to write diagnostics: {err}"))?;
        cli_io
            .diagnostics
            .flush()
            .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
    } else if report.outcome() == Outcome::DiscrepanciesFound {
        writeln!(
            cli_io.diagnostics,
            "{} threads disagree with the signal heuristic; rerun with --execute --full-recompute to repair",
            report.total_mismatched_threads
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
