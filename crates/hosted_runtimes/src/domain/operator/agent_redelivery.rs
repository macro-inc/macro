//! An operator's redelivery of a running agent teammate's environment; see
//! [`crate::domain::agent_redelivery`].

use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument as _;

use super::*;
use crate::domain::agent_redelivery::{
    AgentRedeliveries, AgentRedelivery, AgentRedeliveryError, NotRedeliverable, RedeliveryHandOff,
    redeliverable,
};

impl<Repo, Machines, Registry, Time, SetupNotifier> AgentRedeliveries
    for ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo
        + crate::domain::agent::ComputerAgents
        + crate::domain::ports::OvercommitRepo
        + crate::domain::moves::ComputerMoves,
    Machines: Fleets,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
    Self: Send + Sync + 'static,
{
    async fn redeliver_agent(
        &self,
        computer_id: ComputerId,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        let span = tracing::info_span!(
            "computer.agent.redeliver",
            %computer_id,
            generation = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let redelivered = self.redeliver(computer_id).instrument(span.clone()).await;
        let outcome = match &redelivered {
            Ok(redelivery) if redelivery.delivered => "delivered",
            Ok(_) => "not_delivered",
            Err(AgentRedeliveryError::NotFound) => "not_found",
            Err(AgentRedeliveryError::NotRedeliverable(reason)) => reason.as_ref(),
            Err(AgentRedeliveryError::Computer(_)) => "failed",
        };
        span.record("outcome", outcome);
        redelivered
    }

    async fn redeliver_agent_of(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        let computer_id = self
            .repo
            .live_computer_of_agent(agent)
            .await
            .map_err(internal)?
            .ok_or(AgentRedeliveryError::NotFound)?;
        self.redeliver_agent(computer_id).await
    }
}

impl<Repo, Machines, Registry, Time, SetupNotifier>
    ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo
        + crate::domain::agent::ComputerAgents
        + crate::domain::ports::OvercommitRepo
        + crate::domain::moves::ComputerMoves,
    Machines: Fleets,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
{
    /// Check the computer can take its agent now, then hand it over for its
    /// running guest, under the caller's span.
    async fn redeliver(
        &self,
        computer_id: ComputerId,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        let computer = self.computer(computer_id).await?;
        let generation = computer.enrollment_generation;
        tracing::Span::current().record("generation", generation.get());

        if self
            .repo
            .agent_of(computer_id)
            .await
            .map_err(internal)?
            .is_none()
        {
            return Err(NotRedeliverable::NoAgent.into());
        }
        let harness_id = redeliverable(&computer.state, computer.harness_id)?;
        // A move's cutover, an image upgrade or a runtime update replaces or
        // restarts the guest under it; the environment waits until it is done.
        if self.repo.held(computer_id).await.map_err(internal)? {
            return Err(NotRedeliverable::Held.into());
        }

        let delivered = match self
            .harnesses
            .redeliver_agent(harness_id, computer_id, generation)
            .await
            .map_err(internal)?
        {
            RedeliveryHandOff::Sent => true,
            RedeliveryHandOff::NotSent => false,
            RedeliveryHandOff::UnderWay => return Err(NotRedeliverable::UnderWay.into()),
        };
        Ok(AgentRedelivery::new(computer_id, generation, delivered))
    }
}
