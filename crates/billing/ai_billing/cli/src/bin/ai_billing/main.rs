//! Operator commands for AI billing.

mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal},
    process::ExitCode,
};

use ai_billing_outbound::composition::pg_credit_grant_service;
use clap::Parser;
use rootcause::Report;
use teams_outbound::team_repo::TeamRepositoryImpl;

use inbound::{Cli, Command, Env, Outcome};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    match run(cli).await {
        Ok(Outcome::Declined) => {
            eprintln!("Grant was not approved. Use --yes for an unattended write.");
            Outcome::Declined.into()
        }
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("{error}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> Result<Outcome, Report> {
    let Command::GrantCredits(args) = cli.command;
    let grant = args.grant();
    if args.execute && !args.can_confirm(io::stdin().is_terminal(), io::stderr().is_terminal()) {
        return Ok(Outcome::Declined);
    }

    let secret_id = match cli.env {
        Env::Dev => "macro-db-dev",
        Env::Prod => "macro-db-prod",
    };
    let pool = outbound::connect(secret_id).await?;
    let teams = TeamRepositoryImpl::new(pool.clone());
    let service = pg_credit_grant_service(pool, teams);
    let Some(result) = args
        .run(cli.env, grant, &service, |args, env, id, target| {
            args.confirm(env, id, target, io::stdin().lock(), io::stderr().lock())
        })
        .await?
    else {
        return Ok(Outcome::Declined);
    };
    result.render(cli.json, io::stdout().lock())?;
    Ok(Outcome::Success)
}
