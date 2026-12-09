//! Pulls read-only task snapshots into semantic-eval corpus fixtures.

mod core;
#[path = "../../operator/deployment.rs"]
mod deployment;
mod inbound;
#[path = "../../operator/inbound.rs"]
mod operator_inbound;
mod outbound;

use std::io;
use std::process::ExitCode;

use clap::Parser as _;
use lexical_client::LexicalClient;
use macro_env::Environment;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::core::{pull_explicit, pull_screened};
use crate::deployment::{RejectedTarget, Target};
use crate::inbound::{Cli, CorpusFile, Report, Selection, write_report};
use crate::operator_inbound::Outcome;
use crate::outbound::{HaikuScreen, fetch_by_ids, fetch_candidates, write_corpus};

const COMMAND: &str = "pull_task_corpus";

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
            eprintln!("Corpus pull refused: {error:#}");
            Outcome::Refused.into()
        }
        Err(error) => {
            eprintln!("Corpus pull failed: {error}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<Outcome> {
    let environment = Environment::from(cli.env);
    if let Err(error) =
        deployment::check_process_overrides(environment, std::env::vars_os().map(|(key, _)| key))
    {
        eprintln!("Corpus pull refused: {error}");
        return Ok(Outcome::Refused);
    }

    let selection = cli.selection()?;
    let target = Target::new(environment).await?;
    let options = target.database_options(COMMAND, true).await?;
    let lexical_url = target.lexical_url();
    tracing::info!(%environment, host = options.get_host(), %lexical_url, "starting read-only task corpus pull");

    let pool = deployment::connect(options).await?;
    let lexical =
        LexicalClient::new_without_redirects(target.lexical_key().await?, lexical_url.to_string());

    let report = match selection {
        Selection::VettedIds { ids, out } => {
            let ids: Vec<String> = ids.into_iter().map(String::from).collect();
            let rows = fetch_by_ids(&pool, &ids).await?;
            tracing::info!(
                fetched = rows.len(),
                requested = ids.len(),
                "fetched requested tasks"
            );

            let tasks = pull_explicit(&lexical, rows, cli.concurrency).await;
            Report::Explicit {
                requested: ids.len(),
                corpus: CorpusFile {
                    tasks: write_corpus(&out, tasks)?,
                    path: out,
                },
            }
        }
        Selection::Recent {
            out_title_only,
            out_with_body,
        } => {
            let rows = fetch_candidates(&pool, cli.max_candidates, cli.min_title_chars).await?;
            let scanned = rows.len();
            tracing::info!(scanned, "screening recent tasks");

            let tasks = pull_screened(
                &lexical,
                &HaikuScreen,
                rows,
                cli.limit_per_set,
                cli.concurrency,
            )
            .await;
            Report::Recent {
                scanned,
                dropped: tasks.dropped,
                title_only: CorpusFile {
                    tasks: write_corpus(&out_title_only, tasks.title_only)?,
                    path: out_title_only,
                },
                with_body: CorpusFile {
                    tasks: write_corpus(&out_with_body, tasks.with_body)?,
                    path: out_with_body,
                },
            }
        }
    };

    write_report(io::stdout().lock(), cli.json, &report)?;
    Ok(Outcome::Success)
}
