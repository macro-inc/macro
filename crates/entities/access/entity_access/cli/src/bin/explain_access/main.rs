//! Operator CLI for explaining why a user has (or lacks) access to an entity.

mod inbound;
mod outbound;

use std::{io, process::ExitCode};

use clap::Parser;
use entity_access_core::explain::ExplainAccessServiceImpl;
use entity_access_outbound::PgExplainAccessRepository;
use macro_env::Environment;
use rootcause::Report;
use tracing_subscriber::util::SubscriberInitExt as _;

use inbound::{Cli, Outcome};
use outbound::{Target, TargetError};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    outbound::subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::WARN.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("explain_access failed: {error}");
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(
    name = "explain_access.run",
    skip_all,
    fields(env = %Environment::from(cli.env), entity_type = %cli.entity_type)
)]
async fn run(cli: Cli) -> Result<Outcome, Report> {
    let environment = Environment::from(cli.env);
    if let Err(error) =
        outbound::check_process_overrides(environment, std::env::vars_os().map(|(key, _)| key))
    {
        eprintln!("explain_access refused: {error}");
        return Ok(Outcome::Refused);
    }

    let target = Target::from_environment(environment);
    let options = match target.database_options().await {
        Ok(options) => options,
        Err(TargetError::Refused(error)) => {
            eprintln!("explain_access refused: {error}");
            return Ok(Outcome::Refused);
        }
        Err(TargetError::Failed(error)) => return Err(error),
    };

    tracing::info!(
        environment = %environment,
        host = options.get_host(),
        database = options.get_database().unwrap_or_default(),
        entity_type = %cli.entity_type,
        "explaining entity access"
    );

    let pool = outbound::connect(options).await?;
    let service = ExplainAccessServiceImpl::new(PgExplainAccessRepository::new(pool));
    inbound::execute(&cli, &service, io::stdout().lock()).await
}
