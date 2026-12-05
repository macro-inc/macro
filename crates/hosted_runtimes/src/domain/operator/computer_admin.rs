//! The computer operator as the control plane's `computers` area uses it;
//! see [`crate::domain::computer_admin`].

use macro_user_id::user_id::MacroUserIdStr;

use super::{AgentWake, ComputerOperator};
use crate::domain::agent::ComputerAgents;
use crate::domain::computer_admin::{ComputerOperations, WakeFound};
use crate::domain::ids::{ComputerId, HostId};
use crate::domain::models::ComputerStatusKind;
use crate::domain::moves::{ComputerMove, ComputerMoves, HostMoves};
use crate::domain::ports::{
    ComputerRepo, Fleets, Harnesses, OvercommitRepo, SetupNotices, UsageHistory,
};
use crate::domain::service::{Clock, ComputerError};

impl<Repo, Machines, Registry, Time, SetupNotifier> ComputerOperations
    for ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo + ComputerAgents + OvercommitRepo + UsageHistory + ComputerMoves,
    Machines: Fleets,
    Machines::Fleet: HostMoves,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
    Self: Send + Sync + 'static,
{
    async fn start_move(
        &self,
        computer: ComputerId,
        to_host: HostId,
        by: &str,
    ) -> Result<ComputerMove, ComputerError> {
        ComputerOperator::start_move(self, computer, to_host, by).await
    }

    async fn moves_of(&self, computer: ComputerId) -> Result<Vec<ComputerMove>, ComputerError> {
        ComputerOperator::moves_of(self, computer).await
    }

    async fn retry(&self, computer: ComputerId) -> Result<ComputerStatusKind, ComputerError> {
        Ok(ComputerOperator::retry(self, computer).await?.status)
    }

    async fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<WakeFound, ComputerError> {
        Ok(match ComputerOperator::wake_agent(self, agent).await? {
            AgentWake::NotAComputer => WakeFound::NotAComputer,
            AgentWake::Awake => WakeFound::Awake,
            AgentWake::Woken => WakeFound::Woken,
            AgentWake::Waiting => WakeFound::Waiting,
        })
    }
}
