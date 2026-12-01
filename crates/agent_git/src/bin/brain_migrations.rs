//! Ask agent teammates to run brain migrations, through the agent git
//! service's internal API in one environment (`ENVIRONMENT`, or
//! `OVERRIDE_AGENT_GIT_SERVICE_URL`). See `docs/design/brain-migrations.md`.

use std::path::PathBuf;

use agent_git::client::AgentGitClient;
use agent_git::domain::migrations::MigrationNumber;
use agent_git::domain::migrations::service::AskOutcome;
use clap::{Parser, Subcommand};
use macro_service_urls::AgentGitServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};

/// Seconds in a day, for `--older-than-days`.
const SECONDS_PER_DAY: u32 = 86_400;

#[derive(Parser)]
struct Args {
    /// A file holding the internal API key.
    #[arg(long)]
    internal_api_key_file: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The migrations the service's build carries.
    Catalog,
    /// One teammate's migrations and its answers.
    Status {
        /// The teammate's Macro user.
        agent: String,
    },
    /// Ask one teammate to run a migration.
    Request {
        /// The teammate's Macro user.
        agent: String,
        /// The migration's number.
        number: MigrationNumber,
    },
    /// Ask up to `--batch` teammates that were never asked.
    Rollout {
        /// The migration's number.
        number: MigrationNumber,
        /// How many teammates to ask.
        #[arg(long)]
        batch: u32,
    },
    /// Ask again where a teammate hasn't answered.
    Remind {
        /// The migration's number.
        number: MigrationNumber,
        /// Only teammates asked at least this many days ago.
        #[arg(long, default_value_t = 7)]
        older_than_days: u32,
        /// How many teammates to remind.
        #[arg(long)]
        batch: u32,
    },
}

fn agent(text: String) -> Result<MacroUserIdStr<'static>, Report> {
    MacroUserIdStr::try_from(text).map_err(|_| report!("not a Macro user id"))
}

fn json(value: &impl serde::Serialize) -> Result<String, Report> {
    Ok(serde_json::to_string_pretty(value)?)
}

/// Ask each agent in turn, printing each answer; stops at the first error.
async fn ask_each(
    client: &AgentGitClient,
    agents: Vec<MacroUserIdStr<'static>>,
    ask: impl AsyncFn(&AgentGitClient, &MacroUserIdStr<'static>) -> Result<AskOutcome, Report>,
) -> Result<(), Report> {
    if agents.is_empty() {
        println!("no teammates to ask");
    }
    for agent in agents {
        let outcome = ask(client, &agent).await?;
        println!("{agent}: {}", serde_json::to_string(&outcome)?);
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Report> {
    let args = Args::parse();
    let key = std::fs::read_to_string(&args.internal_api_key_file)?;
    let url = AgentGitServiceUrl::new()?;
    let client = AgentGitClient::new(
        url.to_string().trim_end_matches('/').to_owned(),
        key.trim().to_owned(),
    )?;

    match args.command {
        Command::Catalog => println!("{}", json(&client.migration_catalog().await?)?),
        Command::Status { agent: text } => {
            println!("{}", json(&client.migrations(&agent(text)?).await?)?);
        }
        Command::Request {
            agent: text,
            number,
        } => {
            println!(
                "{}",
                json(&client.request_migration(&agent(text)?, number).await?)?
            );
        }
        Command::Rollout { number, batch } => {
            let agents = client.unasked_for_migration(number, batch).await?;
            ask_each(&client, agents, async |client, agent| {
                Ok(client.request_migration(agent, number).await?)
            })
            .await?;
        }
        Command::Remind {
            number,
            older_than_days,
            batch,
        } => {
            let older_than = older_than_days.saturating_mul(SECONDS_PER_DAY);
            let agents = client
                .waiting_on_migration(number, older_than, batch)
                .await?;
            ask_each(&client, agents, async |client, agent| {
                Ok(client.remind_migration(agent, number).await?)
            })
            .await?;
        }
    }
    Ok(())
}
