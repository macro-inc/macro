//! Operator command for the agent browser residential proxy pool; see
//! [`agent_harness_service::ProxyCli`].

use clap::Parser;
use macro_entrypoint::MacroEntrypoint;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let entrypoint = MacroEntrypoint::default().init();
    let result =
        agent_harness_service::run_proxy_cli(agent_harness_service::ProxyCli::parse()).await;
    entrypoint.shutdown();
    result
}
