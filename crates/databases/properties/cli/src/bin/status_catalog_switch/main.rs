//! Operator CLI that moves tasks from the system Status options to per-catalog
//! copies, or back. Database only: it publishes no events. See
//! docs/runbooks/status-catalog-switch.md.

mod switch;

use std::process::ExitCode;

use anyhow::Context as _;
use clap::{Parser, ValueEnum};
use sqlx::postgres::PgPoolOptions;

use switch::{Catalog, Direction};

/// Catalogs read per page.
const CATALOGS_PER_PAGE: i64 = 100;

/// Copy the system Status options into each personal and team catalog and
/// repoint that catalog's tasks to the copies. Previews by default.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Deployment to target.
    #[arg(long, value_enum)]
    env: Deployment,

    /// Write changes. Omit for a read-only preview.
    #[arg(long)]
    apply: bool,

    /// Repoint tasks back to the system option each copy was made from.
    #[arg(long)]
    undo: bool,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Deployment {
    Dev,
    Prod,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    macro_db_operator::init_tracing();
    match run(cli).await {
        Ok(0) => ExitCode::SUCCESS,
        Ok(failed) => {
            eprintln!("{failed} catalogs failed; rerun to retry them");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("Status catalog switch failed: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Runs every catalog and returns how many failed.
#[tracing::instrument(name = "status_catalog_switch.run", skip_all, fields(apply = cli.apply, undo = cli.undo))]
async fn run(cli: Cli) -> anyhow::Result<usize> {
    macro_db_operator::check_process_overrides(std::env::vars_os().map(|(key, _)| key), &[])?;
    let instance = match cli.env {
        Deployment::Dev => "macro-db-dev",
        Deployment::Prod => "macro-db-prod",
    };
    let aws = macro_db_operator::aws_config()
        .await?
        .context("AWS endpoint overrides are unsupported")?;
    let secret =
        macro_db_operator::secret(&aws_sdk_secretsmanager::Client::new(&aws), instance).await?;
    let mut options = macro_db_operator::database_options(instance, &secret)?
        .application_name("status_catalog_switch");
    if !cli.apply {
        options = options.options([("default_transaction_read_only", "on")]);
    }
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .context("could not connect to the selected database")?;

    let direction = if cli.undo {
        Direction::Undo
    } else {
        Direction::Switch
    };
    let system = switch::system_options(&pool).await?;
    let started_at = switch::database_now(&pool).await?;
    tracing::info!(database = instance, "starting status catalog switch");

    // Page through every catalog. A finished catalog has nothing left to move,
    // so rerunning after an interruption picks up where the last run stopped.
    let (mut catalogs, mut tasks, mut failed) = (0_usize, 0_u64, 0_usize);
    let mut after: Option<Catalog> = None;
    loop {
        let page = switch::catalogs_after(&pool, after.as_ref(), CATALOGS_PER_PAGE).await?;
        let Some(last) = page.last().cloned() else {
            break;
        };
        for catalog in &page {
            catalogs += 1;
            if !cli.apply {
                tasks += switch::tasks_to_move(&pool, &system, catalog, direction).await?;
                continue;
            }
            match switch::run_catalog(&pool, &system, catalog, direction).await {
                Ok(moved) => tasks += moved,
                Err(error) => {
                    // Personal catalog keys are user ids, which hold emails:
                    // log team ids only.
                    let team_id = match catalog {
                        Catalog::Team(team_id) => Some(*team_id),
                        Catalog::Personal(_) => None,
                    };
                    failed += 1;
                    tracing::error!(?team_id, %error, "catalog failed; rerun to retry it");
                }
            }
        }
        tracing::info!(catalogs, tasks, "progress");
        after = Some(last);
    }

    let moved = if cli.apply {
        "tasks_moved"
    } else {
        "tasks_to_move"
    };
    println!(
        "direction: {direction:?}\napply: {}\ncatalogs: {catalogs}\n{moved}: {tasks}\nfailed_catalogs: {failed}",
        cli.apply
    );
    if cli.apply {
        println!("reindex_updated_after: {started_at}");
    }
    Ok(failed)
}
