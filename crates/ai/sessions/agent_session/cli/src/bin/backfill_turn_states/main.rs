//! Operator CLI for initializing missing agent session turn projections.

mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal as _},
    process::ExitCode,
};

use agent_session_core::turn_state::{SessionTurnProjectionRepo, backfill_turn_states};
use agent_session_outbound::postgres::PgAgentSessionRepo;
use anyhow::Context as _;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use clap::Parser;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use tracing_subscriber::util::SubscriberInitExt as _;

use inbound::{Cli, Outcome, Summary};
use outbound::Target;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    DryRun,
    Execute,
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
            eprintln!("Backfill failed: {error}");
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(name = "turn_state_backfill.run", skip_all, fields(mode = ?cli.mode()))]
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
            cli.limit,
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
        limit = cli.limit.get(),
        "starting turn state backfill"
    );
    let pool = outbound::connect(options).await?;
    let repo = PgAgentSessionRepo::new(
        pool.clone(),
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool))),
    );

    let summary = match mode {
        Mode::DryRun => {
            let sessions = repo.unprojected_sessions(cli.limit).await.map_err(|_| {
                anyhow::anyhow!("could not list sessions missing a turn projection")
            })?;
            Summary::DryRun {
                pending: sessions.len(),
            }
        }
        Mode::Execute => {
            let result = backfill_turn_states(&repo, cli.limit)
                .await
                .map_err(|_| anyhow::anyhow!("could not finish backfilling turn projections"))?;
            Summary::Execute {
                examined: result.examined,
                projected: result.projected,
            }
        }
    };

    inbound::write_summary(io::stdout().lock(), cli.json, &summary)?;
    Ok(Outcome::Success)
}
