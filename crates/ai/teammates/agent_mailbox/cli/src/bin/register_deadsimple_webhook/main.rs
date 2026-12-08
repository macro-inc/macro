//! Register the account-wide message.received webhook for one environment.

mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal},
    process::ExitCode,
};

use agent_mailbox_outbound::deadsimple::{DeadSimple, MailboxOwner};
use clap::Parser;
use service_urls::{DeadSimpleApiUrl, EmailServiceUrl};

use inbound::{Cli, Outcome, Target};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    tracing_subscriber::fmt()
        .with_writer(io::stderr)
        // Provider diagnostics can include response-derived data.
        .with_env_filter(concat!(env!("CARGO_CRATE_NAME"), "=warn"))
        .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(message) => {
            eprintln!("{message}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> Result<Outcome, &'static str> {
    let environment = cli.env.into();
    let target = Target::resolve(
        cli.env,
        EmailServiceUrl::new_for_environment(environment)
            .map_err(|_| "Could not read the email service URL override.")?,
        DeadSimpleApiUrl::new_for_environment(environment)
            .map_err(|_| "Could not read the provider API URL override.")?,
    )?;

    let stdin = io::stdin();
    let stderr = io::stderr();
    if !cli
        .confirm(
            &target,
            stdin.is_terminal() && stderr.is_terminal(),
            &mut stdin.lock(),
            &mut stderr.lock(),
        )
        .map_err(|_| "Could not read or write the confirmation prompt.")?
    {
        eprintln!("Registration refused. Approve at a terminal or pass --yes.");
        return Ok(Outcome::Refused);
    }

    let api_key = outbound::load_api_key(target.doppler_config)?;
    let provider = DeadSimple::new(
        target.provider.as_str(),
        api_key,
        MailboxOwner::of(environment),
    )
    .map_err(|_| "Could not build the provider HTTP client.")?;

    let registration = inbound::register(&provider, &target.webhook).await?;
    registration
        .render(
            cli.json,
            &target,
            &mut io::stdout().lock(),
            &mut stderr.lock(),
        )
        .map_err(|_| "Could not write the registration result.")?;
    Ok(Outcome::Success)
}
