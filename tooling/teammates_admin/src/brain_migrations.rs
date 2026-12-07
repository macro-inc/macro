//! Operator reads from the agent git service's brain migration index.

#[cfg(test)]
mod test;

use std::path::PathBuf;

use agent_git_core::migrations::{IndexedMigration, MigrationNumber, MigrationStatus};
use agent_git_outbound::client::{AgentGitClient, AgentGitClientError};
use chrono::{DateTime, Utc};
use clap::Subcommand;
use http::StatusCode;
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use service_urls::AgentGitServiceUrl;

use crate::cli::{Context, Exit, Failure, Outcome};
use crate::table;

#[derive(Debug, Subcommand)]
pub(crate) enum BrainMigrationCommand {
    /// Show one teammate's migration answers.
    Status {
        /// The teammate's Macro user ID.
        #[arg(value_parser = parse_agent)]
        agent: MacroUserIdStr<'static>,
        /// A file holding the internal API key for the selected environment.
        #[arg(long)]
        internal_api_key_file: PathBuf,
    },
    /// List teammates that have not answered this migration.
    Unanswered {
        /// The migration number.
        number: MigrationNumber,
        /// At most this many IDs (the service caps it at 500).
        #[arg(long, default_value_t = 100)]
        limit: u32,
        /// A file holding the internal API key for the selected environment.
        #[arg(long)]
        internal_api_key_file: PathBuf,
    },
}

pub(crate) async fn run(command: BrainMigrationCommand, context: Context) -> Outcome {
    let key_file = match &command {
        BrainMigrationCommand::Status {
            internal_api_key_file,
            ..
        }
        | BrainMigrationCommand::Unanswered {
            internal_api_key_file,
            ..
        } => internal_api_key_file,
    };
    let key = std::fs::read_to_string(key_file).map_err(|error| {
        Failure::new(
            Exit::Failed,
            rootcause::report!("read internal API key file {}: {error}", key_file.display()),
        )
    })?;
    let url = AgentGitServiceUrl::default_for_environment(context.env);
    let client = AgentGitClient::new(
        url.as_str().trim_end_matches('/').to_owned(),
        key.trim().to_owned(),
    )
    .map_err(client_failure)?;

    match command {
        BrainMigrationCommand::Status { agent, .. } => {
            let answers = client.migrations(&agent).await.map_err(client_failure)?;
            let rows: Vec<_> = answers.into_iter().map(StatusRow::from).collect();
            context.print(&rows, |rows| status_table(rows))
        }
        BrainMigrationCommand::Unanswered { number, limit, .. } => {
            let agents = client
                .unanswered_migration(number, limit)
                .await
                .map_err(client_failure)?;
            if agents.is_empty() && !context.json {
                return Ok(());
            }
            context.print(&agents, |agents| unanswered_lines(agents))
        }
    }
}

fn client_failure(error: AgentGitClientError) -> Failure {
    match error {
        AgentGitClientError::Status { status, .. } => {
            let exit = match status {
                StatusCode::BAD_REQUEST => Exit::Invalid,
                StatusCode::NOT_FOUND => Exit::NotFound,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Exit::Unauthorized,
                status if status.is_server_error() => Exit::Unavailable,
                _ => Exit::Failed,
            };
            Failure::new(
                exit,
                rootcause::report!("agent git service answered {status}"),
            )
        }
        AgentGitClientError::TeamMismatch => {
            Failure::new(Exit::Conflict, rootcause::report!("{error}"))
        }
        AgentGitClientError::InvalidInternalCredential => {
            Failure::new(Exit::Invalid, rootcause::report!("{error}"))
        }
        AgentGitClientError::Request(_) => Failure::failed(error),
    }
}

fn parse_agent(value: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    MacroUserIdStr::try_from(value.to_owned()).map_err(|_| "expected a Macro user ID")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusRow {
    number: MigrationNumber,
    status: MigrationStatus,
    decided_at: DateTime<Utc>,
    decided_by: Option<String>,
    reason: Option<String>,
}

impl From<IndexedMigration> for StatusRow {
    fn from(answer: IndexedMigration) -> Self {
        Self {
            number: answer.number,
            status: answer.status,
            decided_at: answer.decided_at,
            decided_by: answer.decided_by,
            reason: answer.reason,
        }
    }
}

fn status_table(rows: &[StatusRow]) -> String {
    let rows: Vec<_> = rows
        .iter()
        .map(|row| {
            vec![
                row.number.to_string(),
                row.status.to_string(),
                row.decided_at.to_rfc3339(),
                table::or_dash(row.decided_by.as_deref().map(str::escape_debug)),
                table::or_dash(row.reason.as_deref().map(str::escape_debug)),
            ]
        })
        .collect();
    table::render(
        &["MIGRATION", "STATUS", "DECIDED AT", "DECIDED BY", "REASON"],
        &rows,
    )
}

fn unanswered_lines(agents: &[MacroUserIdStr<'static>]) -> String {
    agents
        .iter()
        .map(|agent| agent.as_ref())
        .collect::<Vec<_>>()
        .join("\n")
}
