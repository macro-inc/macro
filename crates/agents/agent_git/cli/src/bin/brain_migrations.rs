//! Read how agent teammates answered brain migrations, through the agent git
//! service's internal API in one environment (`ENVIRONMENT`, or
//! `OVERRIDE_AGENT_GIT_SERVICE_URL`). See `docs/design/brain-migrations.md`.

use std::path::PathBuf;

use agent_git_outbound::client::AgentGitClient;
use agent_git_core::migrations::MigrationNumber;
use agent_git_service_url::AgentGitServiceUrl;
use clap::{Parser, Subcommand};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};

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
    /// One teammate's answers.
    Status {
        /// The teammate's Macro user.
        agent: String,
    },
    /// Teammates that haven't answered a migration.
    Unanswered {
        /// The migration's number.
        number: MigrationNumber,
        /// At most this many (the service caps it at 500).
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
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
        Command::Status { agent } => {
            let agent =
                MacroUserIdStr::try_from(agent).map_err(|_| report!("not a Macro user id"))?;
            let rows = client.migrations(&agent).await?;
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::Unanswered { number, limit } => {
            for agent in client.unanswered_migration(number, limit).await? {
                println!("{agent}");
            }
        }
    }
    Ok(())
}
