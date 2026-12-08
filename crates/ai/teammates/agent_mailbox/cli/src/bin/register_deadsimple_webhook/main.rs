//! Register the account-wide message.received webhook for one environment.

mod inbound;

use std::{
    io::{self, IsTerminal},
    process::{Command, ExitCode},
};

use agent_mailbox_outbound::deadsimple::{ApiKey, DeadSimple, MailboxOwner};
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

    let api_key = load_api_key(target.doppler_config)?;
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

fn load_api_key(config: &str) -> Result<ApiKey, &'static str> {
    // Only the selected config is read. Capture both streams so even Doppler's
    // error or debug output cannot reach the terminal.
    let output = Command::new("doppler")
        .args([
            "secrets",
            "get",
            "DEADSIMPLE_API_KEY",
            "--plain",
            "--silent",
            "--no-check-version",
            "--project",
            "email-service",
            "--config",
            config,
        ])
        .env_remove("DOPPLER_CONFIG")
        .env_remove("DOPPLER_PROJECT")
        .output()
        .map_err(|_| "Could not run Doppler. Install the Doppler CLI and authenticate.")?;
    if !output.status.success() {
        return Err("Could not read DEADSIMPLE_API_KEY from the selected Doppler config.");
    }

    let value = String::from_utf8(output.stdout).map_err(|_| "Invalid provider API key.")?;
    let key = value.trim_end_matches(['\r', '\n']);
    if key.is_empty() || key.chars().any(char::is_whitespace) {
        return Err("Invalid provider API key.");
    }
    Ok(ApiKey::new(key.to_owned()))
}
