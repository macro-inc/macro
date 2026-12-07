//! The connector service binary: wires `connector_outbound`'s adapters and
//! `connector_defs`' definitions to `connector_core`, serves
//! `connector_inbound`'s private and public routers on two ports and runs the
//! housekeeping scheduler. See `AGENTS.md` for running it locally.

mod app;
mod config;
mod health;
mod scheduler;

use clap::{Parser, Subcommand};
use macro_entrypoint::MacroEntrypoint;
use rootcause::{Report, report};

use crate::config::{Config, MigrateConfig};

/// The connector service.
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Apply the database migrations to CONNECTOR_DATABASE_URL and exit.
    /// Needs no other configuration; run before a deploy.
    Migrate,
}

#[tokio::main]
async fn main() -> Result<(), Report> {
    match Cli::parse().command {
        Some(Command::Migrate) => migrate().await,
        None => serve().await,
    }
}

/// `connector_service migrate`.
async fn migrate() -> Result<(), Report> {
    let config = MigrateConfig::from_env().map_err(|e| report!("{e}"))?;
    let telemetry = MacroEntrypoint::new(config.environment).init();
    let result = app::migrate(config.connector_database_url.as_ref()).await;
    if let Err(error) = &result {
        tracing::error!(error = ?error, "connector database migration failed");
    }
    telemetry.shutdown();
    result
}

/// The service, until a shutdown signal.
async fn serve() -> Result<(), Report> {
    // Before telemetry starts, so the error goes to stderr: printed with its
    // message, which names the variable.
    let config = Config::from_env().map_err(|e| report!("{e}"))?;
    let settings = config.settings().map_err(|e| report!("{e}"))?;
    let telemetry = MacroEntrypoint::new(settings.environment).init();

    let result = app::run(settings).await;
    if let Err(error) = &result {
        tracing::error!(error = ?error, "connector service stopped with an error");
    }
    telemetry.shutdown();
    result
}
