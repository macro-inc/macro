//! Operator CLI for auditing and backfilling the `source_items` listing projection.

mod core;
mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal as _},
    process::ExitCode,
};

use clap::Parser;
use tracing_subscriber::util::SubscriberInitExt as _;

use inbound::{Cli, Outcome};
use outbound::{PgSourceItemsStore, Target, TargetError};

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
            eprintln!("source_items failed: {error}");
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(
    name = "source_items.run",
    skip_all,
    fields(operation = ?cli.operation())
)]
async fn run(cli: Cli) -> Result<Outcome, rootcause::Report> {
    let stdin = io::stdin();
    let stderr = io::stderr();
    if cli.needs_confirmation() && !(stdin.is_terminal() && stderr.is_terminal()) {
        eprintln!("source_items refused: use a terminal or pass --yes with --execute");
        return Ok(Outcome::Refused);
    }

    if let Err(error) = outbound::check_process_overrides(std::env::vars_os().map(|(key, _)| key)) {
        eprintln!("source_items refused: {error}");
        return Ok(Outcome::Refused);
    }

    let operation = cli.operation();
    let target = match Target::new(cli.env.into()) {
        Ok(target) => target,
        Err(TargetError::Refused(reason)) => {
            eprintln!("source_items refused: {reason}");
            return Ok(Outcome::Refused);
        }
        Err(TargetError::Failed(reason)) => return Err(rootcause::report!("{reason}")),
    };
    let options = match target.database_options(operation.access_mode()).await {
        Ok(options) => options,
        Err(TargetError::Refused(reason)) => {
            eprintln!("source_items refused: {reason}");
            return Ok(Outcome::Refused);
        }
        Err(TargetError::Failed(reason)) => return Err(rootcause::report!("{reason}")),
    };
    let Some(database) = options.get_database().map(str::to_owned) else {
        return Err(rootcause::report!("database name not resolved"));
    };

    if cli.needs_confirmation()
        && !inbound::confirm(
            stdin.lock(),
            stderr.lock(),
            target.environment(),
            options.get_host(),
            &database,
        )
    {
        eprintln!("source_items refused: confirmation was not received");
        return Ok(Outcome::Refused);
    }

    tracing::info!(
        environment = %target.environment(),
        host = options.get_host(),
        database = %database,
        ?operation,
        "starting source_items"
    );
    let pool = outbound::connect(options)
        .await
        .map_err(|reason| rootcause::report!("{reason}"))?;
    let store = PgSourceItemsStore::new(pool);
    let summary = core::execute(&store, operation)
        .await
        .map_err(|error| rootcause::report!("{error}"))?;

    inbound::write_summary(io::stdout().lock(), cli.json, &summary)?;
    if let Some(message) = inbound::failure_message(&summary) {
        eprintln!("source_items failed: {message}");
    }
    Ok(Outcome::from_summary(&summary))
}
