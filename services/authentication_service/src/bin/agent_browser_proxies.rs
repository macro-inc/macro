//! Operator command for the agent browser residential proxy pool; see
//! `authentication_service::ProxyCli`.

use clap::Parser;
use macro_entrypoint::MacroEntrypoint;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    MacroEntrypoint::default().init();
    authentication_service::run_proxy_cli(authentication_service::ProxyCli::parse()).await
}
