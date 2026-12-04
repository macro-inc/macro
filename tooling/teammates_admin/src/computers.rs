//! `teammates_admin computers`: Firecracker computer operations, through
//! agent_harness_service's internal `/internal/computers` and
//! `/internal/agents` routes; the harness holds the database and macrod's
//! sockets.
//!
//! `redeliver` hands a running agent teammate its environment again, so a
//! change to what the environment holds reaches an agent past its first
//! start. It prints ids and the outcome only.

use std::str::FromStr;
use std::time::Duration;

use hosted_runtimes::domain::agent_redelivery::{AgentRedelivery, Revocation};
use hosted_runtimes::domain::ids::ComputerId;
use macro_user_id::user_id::MacroUserIdStr;

use crate::confirm;
use crate::harness::Harness;

#[cfg(test)]
mod test;

/// Past the harness's wait for the replica holding macrod's socket.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, clap::Subcommand)]
pub enum ComputerCommand {
    /// Hand a running agent teammate its environment again (issued afresh
    /// for its running guest), so the guest installs it and restarts the
    /// agent. The agent's previous API key stops working once the agent
    /// reports online with the new one; its repository token and browser
    /// network key are replaced at once. Refused for a computer that isn't
    /// running, has no macrod connected, is being moved or upgraded, or
    /// whose agent is still starting for the first time.
    Redeliver {
        /// The agent teammate: its computer's id, or its user id
        /// (`macro|<agent email>`).
        agent: Teammate,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// An agent teammate, by its computer or its account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Teammate {
    /// Its computer's id.
    Computer(ComputerId),
    /// Its user id.
    Agent(MacroUserIdStr<'static>),
}

impl FromStr for Teammate {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(computer) = value.parse::<uuid::Uuid>() {
            return Ok(Self::Computer(ComputerId::new_from_uuid(computer)));
        }
        MacroUserIdStr::try_from(value.to_owned())
            .map(Self::Agent)
            .map_err(|_| "neither a computer id nor an agent user id".to_owned())
    }
}

impl Teammate {
    /// The harness route that redelivers it.
    fn redeliver_route(&self) -> String {
        match self {
            Self::Computer(computer) => format!("/internal/computers/{computer}/agent/redeliver"),
            Self::Agent(agent) => format!("/internal/agents/{}/redeliver", agent.as_ref()),
        }
    }

    /// What it was named as, for the typed confirmation.
    fn typed(&self) -> String {
        match self {
            Self::Computer(computer) => computer.to_string(),
            Self::Agent(agent) => agent.as_ref().to_owned(),
        }
    }
}

/// Run one `computers` subcommand.
pub async fn run(command: ComputerCommand) -> Result<(), rootcause::Report> {
    match command {
        ComputerCommand::Redeliver { agent, yes } => {
            if !yes {
                confirm::typed(
                    "This issues the agent fresh credentials and restarts it",
                    &agent.typed(),
                )?;
            }
            let harness = Harness::new(REQUEST_TIMEOUT)?;
            let redelivered: AgentRedelivery =
                harness.post(&agent.redeliver_route(), None::<&()>).await?;
            println!("{}", outcome(&redelivered));
            if !redelivered.delivered {
                return Err(rootcause::report!("the environment was not handed over"));
            }
        }
    }
    Ok(())
}

/// One line on what a redelivery did.
fn outcome(redelivered: &AgentRedelivery) -> String {
    let handed = if redelivered.delivered {
        "handed over"
    } else {
        "not handed over"
    };
    let previous_key = match redelivered.revocation {
        Revocation::Pending => "revoked once the agent reports online with the new one",
        Revocation::Kept => "kept",
    };
    format!(
        "computer {} generation {}: environment {handed}; previous API key {previous_key}",
        redelivered.computer_id, redelivered.generation
    )
}
