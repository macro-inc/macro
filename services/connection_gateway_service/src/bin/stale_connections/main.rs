//! Operator CLI for scanning and optionally deleting stale WebSocket connections.

mod core;
mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::io::{self, BufRead, BufReader, IsTerminal as _, Write};
use std::process::ExitCode;

use chrono::{DateTime, Utc};
use clap::Parser as _;
use macro_env::Environment;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{
    CleanupReport, CleanupRequest, ConnectionStore, DeleteEvent, DeleteStats, Mode,
    delete_stale_connections, scan_stale_connections,
};
use crate::inbound::{Cli, Outcome, confirm_delete, write_report};
use crate::outbound::{ResolvedTarget, check_process_overrides};

const PROGRESS_INTERVAL: usize = 100;
const NON_TTY_REFUSAL: &str =
    "Refused: --execute requires an interactive terminal for confirmation, or pass --yes";

struct CliIo<R, W, E> {
    stdin_is_terminal: bool,
    stderr_is_terminal: bool,
    input: R,
    stdout: W,
    diagnostics: E,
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
            eprintln!("stale_connections failed: {error:#}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<Outcome> {
    let stdin_is_terminal = io::stdin().is_terminal();
    let stderr_is_terminal = io::stderr().is_terminal();
    if !cli.can_confirm(stdin_is_terminal, stderr_is_terminal) {
        eprintln!("{NON_TTY_REFUSAL}");
        return Ok(Outcome::Refused);
    }

    let environment = Environment::from(cli.env);
    if let Err(error) = check_process_overrides(environment, std::env::vars_os().map(|(k, _)| k)) {
        eprintln!("Refused: {error:#}");
        return Ok(Outcome::Refused);
    }

    let target = ResolvedTarget::from_env(environment, cli.table.as_deref())?;
    let store = target.connect_store().await?;

    // Do not hold stdin/stdout/stderr locks across `.await` points or tracing
    // calls (the tracing subscriber writes to stderr).
    let mut io = CliIo {
        stdin_is_terminal,
        stderr_is_terminal,
        input: BufReader::new(io::stdin()),
        stdout: io::stdout(),
        diagnostics: io::stderr(),
    };
    run_with_io(&cli, &target, &store, Utc::now(), &mut io).await
}

async fn run_with_io<S, R, W, E>(
    cli: &Cli,
    target: &ResolvedTarget,
    store: &S,
    scanned_at: DateTime<Utc>,
    io: &mut CliIo<R, W, E>,
) -> anyhow::Result<Outcome>
where
    S: ConnectionStore,
    R: BufRead,
    W: Write,
    E: Write,
{
    if !cli.can_confirm(io.stdin_is_terminal, io.stderr_is_terminal) {
        writeln!(io.diagnostics, "{NON_TTY_REFUSAL}")?;
        io.diagnostics.flush()?;
        return Ok(Outcome::Refused);
    }

    let mode = cli.mode();
    tracing::info!(
        environment = %target.environment,
        table = %target.table,
        ?mode,
        timeout_ms = cli.timeout_ms.get(),
        "starting stale connections scan"
    );

    let now_ms = u64::try_from(scanned_at.timestamp_millis()).unwrap_or(0);
    let summary = scan_stale_connections(store, now_ms, cli.timeout_ms.get()).await?;

    let delete_stats = match mode {
        Mode::DryRun => DeleteStats::default(),
        Mode::Execute if summary.stale_count() == 0 => DeleteStats::default(),
        Mode::Execute => {
            if cli.needs_confirmation()
                && !confirm_delete(
                    &mut io.input,
                    &mut io.diagnostics,
                    target.environment,
                    &target.table,
                    summary.stale_count(),
                )?
            {
                writeln!(
                    io.diagnostics,
                    "Refused: confirmation was not received; no connections were deleted"
                )?;
                io.diagnostics.flush()?;
                return Ok(Outcome::Refused);
            }

            delete_stale_connections(store, &summary.stale_keys, |event| match event {
                DeleteEvent::Progress { deleted, total } => {
                    if deleted.is_multiple_of(PROGRESS_INTERVAL) || deleted == total {
                        let _ = writeln!(
                            io.diagnostics,
                            "Deleted {deleted}/{total} stale connections..."
                        );
                        let _ = io.diagnostics.flush();
                    }
                }
                DeleteEvent::Failed { key, error } => {
                    let _ = writeln!(
                        io.diagnostics,
                        "Failed to delete {}/{}: {error:#}",
                        key.pk, key.sk
                    );
                    let _ = io.diagnostics.flush();
                }
            })
            .await
        }
    };

    let report = CleanupReport::from_scan(
        CleanupRequest {
            environment: target.environment,
            table: target.table.clone(),
            mode,
            timeout_ms: cli.timeout_ms.get(),
            scanned_at,
        },
        summary,
        delete_stats,
    );

    if report.skipped_items > 0 {
        let noun = if report.skipped_items == 1 {
            "item"
        } else {
            "items"
        };
        writeln!(
            io.diagnostics,
            "Skipped {} malformed {noun} missing PK or SK",
            report.skipped_items
        )?;
        io.diagnostics.flush()?;
    }

    write_report(&mut io.stdout, cli.json, &report)?;

    if report.failed_deletions > 0 {
        Ok(Outcome::Failed)
    } else {
        Ok(Outcome::Success)
    }
}
