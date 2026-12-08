//! Operator CLI for repairing missed teammate direct messages.

mod core;
mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal as _},
    process::ExitCode,
};

use anyhow::Context as _;
use channels_core::service::ChannelServiceImpl;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use clap::Parser;
use teams_outbound::team_repo::TeamRepositoryImpl;
use tracing_subscriber::util::SubscriberInitExt as _;

use inbound::{Cli, Outcome};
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

#[tracing::instrument(name = "teammate_dm_backfill.run", skip_all, fields(mode = %cli.mode()))]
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
        %mode,
        "starting teammate direct-message backfill"
    );
    let db = outbound::connect(options).await?;
    let teams = TeamRepositoryImpl::new(db.clone());
    let channels = ChannelServiceImpl::new(PgChannelsRepo::new(db));
    let summary = core::backfill(&teams, &channels, mode).await?;

    inbound::write_summary(io::stdout().lock(), cli.json, &summary)?;
    Ok(Outcome::from_summary(&summary))
}
