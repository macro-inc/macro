//! Read brain migration status in one explicitly selected environment.

mod inbound;

use std::process::ExitCode;

use agent_git_outbound::client::AgentGitClient;
use clap::Parser;
use rootcause::Report;
use service_urls::AgentGitServiceUrl;

use inbound::{Cli, Outcome};

#[tokio::main]
async fn main() -> ExitCode {
    let outcome = match run(Cli::parse()).await {
        Ok(()) => Outcome::Success,
        Err(error) => {
            eprintln!("{error}");
            Outcome::Failed
        }
    };
    outcome.into()
}

async fn run(cli: Cli) -> Result<(), Report> {
    let key = std::fs::read_to_string(&cli.internal_api_key_file)?;
    let url = AgentGitServiceUrl::default_for_environment(cli.env.into());
    let client = AgentGitClient::new(
        url.as_str().trim_end_matches('/').to_owned(),
        key.trim().to_owned(),
    )?;

    cli.command.run(&client).await
}
