//! The computer operator as the control plane's `computers` area uses it;
//! see [`crate::domain::computer_admin`].

use macro_user_id::user_id::MacroUserIdStr;

use super::{AgentWake, ComputerOperator, internal};
use crate::domain::agent::ComputerAgents;
use crate::domain::computer_admin::{
    ComputerFacts, ComputerOperations, ComputerQuery, ComputerRuntimeVersions, ComputerSearches,
    WakeFound,
};
use crate::domain::ids::{ComputerId, HostId};
use crate::domain::models::ComputerRecord;
use crate::domain::models::ComputerStatusKind;
use crate::domain::moves::{ComputerMove, ComputerMoves, HostMoves};
use crate::domain::ports::{
    ComputerRepo, Fleets, Harnesses, OvercommitRepo, SetupNotices, UsageHistory,
};
use crate::domain::service::{Clock, ComputerError};

impl<Repo, Machines, Registry, Time, SetupNotifier> ComputerOperations
    for ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo
        + ComputerAgents
        + OvercommitRepo
        + UsageHistory
        + ComputerMoves
        + ComputerRuntimeVersions
        + ComputerSearches,
    Machines: Fleets,
    Machines::Fleet: HostMoves,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
    Self: Send + Sync + 'static,
{
    async fn list(&self, query: &ComputerQuery) -> Result<Vec<ComputerFacts>, ComputerError> {
        let found = self.repo.search(query).await.map_err(internal)?;
        let mut computers = Vec::with_capacity(found.len());
        // One at a time: a list is at most a hundred, and each reads what its
        // computer runs as `show` does.
        for computer in found {
            if let Some(facts) = self.show(computer).await? {
                computers.push(facts);
            }
        }
        Ok(computers)
    }

    async fn show(&self, computer: ComputerId) -> Result<Option<ComputerFacts>, ComputerError> {
        let Some(record) = self.repo.get(computer).await.map_err(internal)? else {
            return Ok(None);
        };
        let running = self
            .repo
            .running_runtime(computer)
            .await
            .map_err(internal)?;
        let runtime_version = running
            .as_ref()
            .and_then(|running| running.release.as_ref())
            .map(ToString::to_string);
        let runtime_bundle = running.map(|running| running.bundle.commit);
        Ok(Some(match record {
            ComputerRecord::Healthy(found) => {
                let counts = self
                    .repo
                    .agent_counts(&[computer])
                    .await
                    .map_err(internal)?;
                let status = found
                    .status(
                        counts.get(&computer).copied().unwrap_or(0),
                        self.clock.now(),
                    )
                    .status;
                ComputerFacts {
                    id: found.id,
                    team_id: found.team_id,
                    host: Some(found.host),
                    status,
                    image: found.image.as_ref().map(ToString::to_string),
                    runtime_version,
                    runtime_bundle,
                    enrollment_generation: Some(found.enrollment_generation),
                    hibernated: found.hibernated_at.is_some(),
                    enrolled_at: found.enrolled_at,
                    created_at: Some(found.created_at),
                    setup: found.state.setup.clone(),
                }
            }
            ComputerRecord::NeedsAttention {
                id,
                team_id,
                host_id,
                ..
            } => ComputerFacts {
                id,
                team_id,
                host: host_id,
                status: ComputerStatusKind::NeedsAttention,
                image: None,
                runtime_version,
                runtime_bundle,
                enrollment_generation: None,
                hibernated: false,
                enrolled_at: None,
                created_at: None,
                setup: None,
            },
        }))
    }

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
