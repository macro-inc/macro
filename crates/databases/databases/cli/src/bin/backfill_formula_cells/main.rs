//! Operator CLI for materializing formula cells created before values were stored.

mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal as _},
    process::ExitCode,
    time::Instant,
};

use anyhow::Context as _;
use clap::Parser;
use databases_outbound::backfill::{backfill_table, tables_with_formulas};
use tracing_subscriber::util::SubscriberInitExt as _;

use inbound::{Cli, Mode, Outcome, Summary};
use outbound::Target;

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
            eprintln!("Backfill failed: {error}");
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(name = "formula_cell_backfill.run", skip_all, fields(mode = ?cli.mode()))]
async fn run(cli: Cli) -> anyhow::Result<Outcome> {
    let stdin = io::stdin();
    let stderr = io::stderr();
    if cli.needs_confirmation() && !(stdin.is_terminal() && stderr.is_terminal()) {
        eprintln!("Backfill refused: use a terminal or pass --yes with --execute");
        return Ok(Outcome::Refused);
    }

    if let Err(error) = outbound::check_process_overrides(std::env::vars_os().map(|(key, _)| key)) {
        eprintln!("Backfill refused: {error}");
        return Ok(Outcome::Refused);
    }

    let target = Target::new(cli.env.into())?;
    let mode = cli.mode();
    let options = target.database_options(mode).await?;
    let database = options
        .get_database()
        .context("database name not resolved")?;
    if cli.needs_confirmation()
        && !inbound::confirm(
            stdin.lock(),
            stderr.lock(),
            target.environment(),
            options.get_host(),
            database,
        )
    {
        eprintln!("Backfill refused: confirmation was not received");
        return Ok(Outcome::Refused);
    }

    tracing::info!(
        environment = %target.environment(),
        host = options.get_host(),
        database,
        ?mode,
        "starting formula cell backfill"
    );
    let pool = outbound::connect(options).await?;
    let tables = tables_with_formulas(&pool)
        .await
        .map_err(|_| anyhow::anyhow!("could not list tables with formula columns"))?;

    let summary = match mode {
        Mode::DryRun => Summary::DryRun {
            tables: tables
                .into_iter()
                .map(inbound::FormulaTable::from)
                .collect(),
        },
        Mode::Execute => {
            let table_count = tables.len();
            let mut changed = 0;
            let mut unchanged = 0;
            let mut failed = 0;
            for (database_id, table_id) in tables {
                let started = Instant::now();
                match backfill_table(&pool, database_id, table_id).await {
                    Ok(backfill) => {
                        if backfill.changed {
                            changed += 1;
                        } else {
                            unchanged += 1;
                        }
                        tracing::info!(
                            %database_id,
                            %table_id,
                            rows = backfill.rows,
                            changed = backfill.changed,
                            elapsed_ms = started.elapsed().as_millis(),
                            "processed formula cells"
                        );
                    }
                    Err(_) => {
                        failed += 1;
                        tracing::error!(
                            %database_id,
                            %table_id,
                            elapsed_ms = started.elapsed().as_millis(),
                            "failed to backfill formula cells"
                        );
                    }
                }
            }
            Summary::Execute {
                table_count,
                changed,
                unchanged,
                failed,
            }
        }
    };

    inbound::write_summary(io::stdout().lock(), cli.json, &summary)?;
    Ok(Outcome::from_summary(&summary))
}
