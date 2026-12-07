#[cfg(test)]
mod test;

use std::path::PathBuf;
use std::process::ExitCode;

use agent_git_core::migrations::MigrationNumber;
use agent_git_outbound::client::AgentGitClient;
use clap::{Parser, Subcommand, ValueEnum};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

#[derive(Debug, Parser)]
#[command(about = "Read brain migration status")]
pub(crate) struct Cli {
    /// The environment whose agent git service to read.
    #[arg(long, value_enum)]
    pub(crate) env: Env,
    /// A file holding the internal API key for the selected environment.
    #[arg(long)]
    pub(crate) internal_api_key_file: PathBuf,
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Env {
    Dev,
    Prod,
}

impl From<Env> for Environment {
    fn from(env: Env) -> Self {
        match env {
            Env::Dev => Self::Develop,
            Env::Prod => Self::Production,
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// One teammate's answers, as JSON.
    Status {
        /// The teammate's Macro user ID.
        #[arg(value_parser = parse_agent)]
        agent: MacroUserIdStr<'static>,
    },
    /// Teammates that haven't answered a migration, one ID per line.
    Unanswered {
        /// The migration's number.
        number: MigrationNumber,
        /// At most this many (the service caps it at 500).
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
}

impl Command {
    pub(crate) async fn run(self, client: &AgentGitClient) -> Result<(), Report> {
        match self {
            Self::Status { agent } => {
                let rows = client.migrations(&agent).await?;
                println!("{}", serde_json::to_string_pretty(&rows)?);
            }
            Self::Unanswered { number, limit } => {
                for agent in client.unanswered_migration(number, limit).await? {
                    println!("{agent}");
                }
            }
        }
        Ok(())
    }
}

fn parse_agent(value: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    MacroUserIdStr::try_from(value.to_owned()).map_err(|_| "expected a Macro user ID")
}

pub(crate) enum Outcome {
    Success,
    Failed,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
        }
    }
}
