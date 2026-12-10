//! Operator CLI for backfilling `email_threads.has_pdf_attachment`,
//! `has_image_attachment`, and `has_document_attachment`.
//!
//! Supports two passes:
//! - Canary user pass (`--macro-id` / `MACRO_IDS`): flags each user's links one statement
//!   each, refusing mailboxes with more than 20,000 threads.
//! - Heap-block table pass (default in dry-run, `--all-blocks` with `--execute`): walks
//!   `email_attachments` in heap-block order with short transactions, splitting batches on
//!   statement timeout and skipping locked threads.
//!
//! Runs in read-only dry-run mode by default (`default_transaction_read_only=on`). Pass
//! `--execute` with explicit `--macro-id` (or `MACRO_IDS`) or `--all-blocks` to update
//! PostgreSQL rows.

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
    AttachmentFlagBackfillStore, BackfillMode, BackfillRequest, BackfillScope, CliScopeInputs,
    Concurrency, ConfigError, EnvScopeInputs, Outcome, PassReport, ScopeError, TargetRefusal,
    ValidatedPostgresTarget, execute_backfill, parse_postgres_url, resolve_backfill_scope,
    resolve_concurrency, validate_ambient_environment, validate_process_overrides,
};
use crate::inbound::{Cli, confirm_execute, write_report};
use crate::outbound::{PgAttachmentFlagBackfillStore, RawEnvConfig};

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
    scope: BackfillScope,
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
                "backfill_attachment_flags failed: {}",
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
    if resolved.mode == BackfillMode::Execute && cli.needs_confirmation() {
        let approved = confirm_execute(
            BufReader::new(io::stdin()),
            io::stderr(),
            resolved.environment,
            &resolved.postgres.sanitized_display(),
            &resolved.scope,
            resolved.concurrency,
        )
        .map_err(|err| report!("failed to read confirmation input: {err}"))?;

        if !approved {
            write_stderr_line(&format!("Refused: {}", TargetRefusal::ConfirmationDeclined));
            return Ok(Outcome::Refused);
        }
    }

    let store = PgAttachmentFlagBackfillStore::connect(
        &resolved.postgres,
        resolved.concurrency,
        resolved.mode,
    )
    .await?;

    let request = BackfillRequest {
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

    run_with_io(&cli, request, resolved.scope, &store, false, &mut cli_io).await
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

    let cli_scope = CliScopeInputs {
        macro_ids: &cli.macro_ids,
        all_blocks: cli.all_blocks,
        start_block: cli.start_block,
        end_block: cli.end_block,
        blocks_per_batch: cli.blocks_per_batch,
        pause_ms: cli.pause_ms,
    };
    let env_scope = EnvScopeInputs {
        macro_ids: raw_env.macro_ids.as_deref(),
        start_block: raw_env.start_block.as_deref(),
        end_block: raw_env.end_block.as_deref(),
        blocks_per_batch: raw_env.blocks_per_batch.as_deref(),
        pause_ms: raw_env.pause_ms.as_deref(),
    };

    let scope = match resolve_backfill_scope(&cli_scope, &env_scope, mode) {
        Ok(scope) => scope,
        Err(ScopeError::Refusal(refusal)) => return Ok(StartupDecision::Refused(refusal)),
        Err(ScopeError::Config(err)) => return Err(Report::new(err).into_dynamic()),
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
        scope,
        concurrency,
    })))
}

async fn run_with_io<S, R, W, E>(
    cli: &Cli,
    request: BackfillRequest,
    scope: BackfillScope,
    store: &S,
    prompt_before_run: bool,
    cli_io: &mut CliIo<R, W, E>,
) -> Result<Outcome, Report>
where
    S: AttachmentFlagBackfillStore,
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

        if request.mode == BackfillMode::Execute && cli.needs_confirmation() {
            let approved = confirm_execute(
                &mut cli_io.input,
                &mut cli_io.diagnostics,
                request.environment,
                &request.database,
                &scope,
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

    let report = execute_backfill(store, request, scope).await?;
    write_report(&mut cli_io.stdout, cli.json, &report)?;

    match &report.pass {
        PassReport::Users(users) if users.failed_users > 0 => {
            let noun = if users.failed_users == 1 {
                "user"
            } else {
                "users"
            };
            // Never echo raw macro IDs / email addresses to stderr; the stdout report lists per-user status.
            writeln!(
                cli_io.diagnostics,
                "{} {noun} failed; inspect the stdout report and rerun with --macro-id to retry (or --all-blocks for large mailboxes)",
                users.failed_users
            )
            .map_err(|err| report!("failed to write diagnostics: {err}"))?;
            cli_io
                .diagnostics
                .flush()
                .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
        }
        PassReport::Blocks(blocks) if !blocks.completed => {
            writeln!(
                cli_io.diagnostics,
                "heap-block pass stopped; resume with --start-block {}",
                blocks.next_start_block
            )
            .map_err(|err| report!("failed to write diagnostics: {err}"))?;
            cli_io
                .diagnostics
                .flush()
                .map_err(|err| report!("failed to flush diagnostics: {err}"))?;
        }
        PassReport::Users(_) | PassReport::Blocks(_) => {}
    }

    Ok(report.outcome())
}

fn write_stderr_line(message: &str) {
    let mut stderr = io::stderr();
    let _ = writeln!(stderr, "{message}");
    let _ = stderr.flush();
}
