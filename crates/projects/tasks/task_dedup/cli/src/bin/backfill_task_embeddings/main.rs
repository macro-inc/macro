//! Operator CLI for backfilling task duplicate embeddings.

mod core;
#[path = "../../operator/deployment.rs"]
mod deployment;
mod inbound;
#[path = "../../operator/inbound.rs"]
mod operator_inbound;
mod outbound;

use std::io::{self, IsTerminal as _};
use std::process::ExitCode;

use anyhow::Context as _;
use clap::Parser as _;
use embedding::embedding_provider::openai::TextEmbedding3Small;
use lexical_client::LexicalClient;
use macro_env::Environment;
use task_dedup_outbound::postgres::PgTaskVectorDb;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{Report, backfill, clear};
use crate::deployment::{RejectedTarget, Target};
use crate::inbound::{Cli, Mode, can_confirm, confirm, write_report};
use crate::operator_inbound::Outcome;
use crate::outbound::{Embedder, embedding_key};

const COMMAND: &str = "backfill_task_embeddings";

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    deployment::subscriber(
        COMMAND,
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) if error.is::<RejectedTarget>() => {
            eprintln!("Backfill refused: {error:#}");
            Outcome::Refused.into()
        }
        Err(error) => {
            eprintln!("Backfill failed: {error}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<Outcome> {
    let environment = Environment::from(cli.env);
    let mode = cli.mode();
    let stdin = io::stdin();
    let stderr = io::stderr();

    if let Err(error) =
        deployment::check_process_overrides(environment, std::env::vars_os().map(|(key, _)| key))
    {
        eprintln!("Backfill refused: {error}");
        return Ok(Outcome::Refused);
    }
    if mode.action().is_some() && !can_confirm(cli.yes, stdin.is_terminal(), stderr.is_terminal()) {
        eprintln!("Backfill refused: use a terminal or pass --yes with --execute");
        return Ok(Outcome::Refused);
    }

    let target = Target::new(environment).await?;
    let options = target
        .database_options(COMMAND, mode == Mode::DryRun)
        .await?;
    let host = options.get_host();
    let database = options.get_database().context("missing database name")?;
    if let Some(action) = mode.action()
        && !cli.yes
        && !confirm(
            stdin.lock(),
            stderr.lock(),
            environment,
            host,
            database,
            action,
        )
    {
        eprintln!("Backfill refused: confirmation was not received");
        return Ok(Outcome::Refused);
    }

    tracing::info!(%environment, host, database, ?mode, "starting task embedding backfill");
    let pool = deployment::connect(options).await?;
    let report = match mode {
        Mode::Clear => clear(&pool)
            .await
            .context("could not clear task embeddings")?,
        Mode::DryRun | Mode::Execute => {
            let embedder = if mode == Mode::Execute {
                Some(Embedder {
                    pg: pool.clone(),
                    lexical: LexicalClient::new_without_redirects(
                        target.lexical_key().await?,
                        target.lexical_url().to_string(),
                    ),
                    embedder: TextEmbedding3Small::new(embedding_key(environment, &target).await?),
                    vector_db: PgTaskVectorDb::new(pool.clone()),
                })
            } else {
                None
            };
            backfill(
                &pool,
                embedder.as_ref(),
                cli.selection(),
                cli.concurrency,
                |done, selected, result| match result {
                    Ok(()) => tracing::debug!(done, selected, "processed task embedding"),
                    Err(stage) => {
                        tracing::warn!(done, selected, ?stage, "could not process task embedding");
                    }
                },
            )
            .await
            .context("could not select tasks for backfill")?
        }
    };

    write_report(io::stdout().lock(), cli.json, &report)?;
    Ok(match report {
        Report::Execute { failed: 1.., .. } => Outcome::Failed,
        Report::DryRun { .. } | Report::Execute { .. } | Report::Clear => Outcome::Success,
    })
}
