//! The connector service binary: wires `connector_outbound`'s adapters and
//! `connector_defs`' definitions to `connector_core`, serves
//! `connector_inbound`'s private and public routers on two ports and runs the
//! housekeeping scheduler. See `AGENTS.md` for running it locally.

mod app;
mod config;
mod health;
mod scheduler;
mod transport_placeholder;

use macro_entrypoint::MacroEntrypoint;
use rootcause::Report;

use crate::config::Config;

#[tokio::main]
async fn main() -> Result<(), Report> {
    let config = Config::from_env()?;
    let settings = config.settings()?;
    let telemetry = MacroEntrypoint::new(settings.environment).init();

    let result = app::run(settings).await;
    if let Err(error) = &result {
        tracing::error!(error = ?error, "connector service stopped with an error");
    }
    telemetry.shutdown();
    result
}
