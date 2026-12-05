//! The `agents` area over `team_agents`' [`AgentAdmin`].

use hosted_runtimes::domain::computer_admin::ComputerOperations;
use team_agents::domain::agent_admin::{
    AgentAdmin, AgentAdminError, AgentCommand, AgentDirectory, AgentOutcome, AgentRemovals,
};
use team_agents::domain::browser_proxies::BrowserProxyService;
use team_agents::domain::models::TeamAgentError;
use team_agents::domain::oversight::AgentMailboxReader;
use team_agents::domain::ports::{Computers, TeamAgentRepository};

use crate::domain::{AdminError, AgentsArea};

impl<Repository, Computer, Removals, Mail, Pool, Operations> AgentsArea
    for AgentAdmin<Repository, Computer, Removals, Mail, Pool, Operations>
where
    Repository: TeamAgentRepository + AgentDirectory,
    Computer: Computers,
    Removals: AgentRemovals,
    Mail: AgentMailboxReader,
    Pool: BrowserProxyService + 'static,
    Operations: ComputerOperations,
{
    async fn run(&self, command: AgentCommand) -> Result<AgentOutcome, AdminError> {
        AgentAdmin::run(self, command).await.map_err(admin_error)
    }
}

fn admin_error(error: AgentAdminError) -> AdminError {
    let message = error.to_string();
    match error {
        AgentAdminError::Unconfirmed | AgentAdminError::UserId | AgentAdminError::Reason => {
            AdminError::Invalid { message }
        }
        AgentAdminError::NotFound => AdminError::NotFound { message },
        AgentAdminError::Changed(_) | AgentAdminError::NotRestartable(_) => {
            AdminError::Conflict { message }
        }
        AgentAdminError::NoFleet => AdminError::Unavailable { message },
        AgentAdminError::Agents(error) => {
            tracing::error!(error = ?error, "agents command failed");
            match error {
                TeamAgentError::Forbidden(_) => AdminError::Refused { message },
                _ => AdminError::Upstream {
                    message: "a service the command needs failed".to_owned(),
                },
            }
        }
    }
}
