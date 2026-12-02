//! The fan-out cap at dispatch: a turn of a session caused in an agent
//! teammate's chain runs only while that teammate holds fewer than the cap of
//! such sessions running. Otherwise it stays in the session's durable queue
//! until the sweep (`AgentHarnessService::wake_waiting_sessions`) finds a
//! slot free for it.

use super::*;
use crate::domain::fanout::SlotClaim;
use trigger_context::origin::Root;

impl<
    Sessions,
    Containers,
    Announcer,
    Runtimes,
    PromptContext,
    PromptComposer,
    Egress,
    Lifecycle,
    Notifier,
>
    AgentHarnessInner<
        Sessions,
        Containers,
        Announcer,
        Runtimes,
        PromptContext,
        PromptComposer,
        Egress,
        Lifecycle,
        Notifier,
    >
where
    Sessions: AgentSessionService,
    Containers: ContainerManager,
    Announcer: SessionAnnouncer,
    Runtimes: RuntimeConnections,
    PromptContext: MessagePromptContext,
    PromptComposer: AgentPromptComposer,
    Egress: SandboxEgressProvisioner,
    Lifecycle: AgentSessionLifecyclePublisher,
    Notifier: AgentSessionNotifier,
{
    /// The teammate whose cap a session's turns count against: the root of
    /// the chain that caused it (a mention, an assignment, a project's
    /// inherited assignment, or work a tool handed an agent), when that root
    /// is a teammate. Sessions caused in a chain a person or a routine
    /// started, and sessions anyone asked for directly, are never held.
    pub(super) async fn fanout_teammate(
        &self,
        session: &AgentSession,
    ) -> Result<Option<MacroUserIdStr<'static>>> {
        if !session.origin.caused_by_action() {
            return Ok(None);
        }
        let Some(Root::Person { user }) = session.origin.chain_root() else {
            return Ok(None);
        };
        Ok(self.fanout.is_teammate(&user).await?.then_some(user))
    }

    /// Whether the session's next turn must wait for a slot. Claiming keeps
    /// its place in line across repeats.
    #[tracing::instrument(
        name = "agent.fanout.admit",
        err,
        skip_all,
        fields(
            agent.session.id = %session.id,
            agent.fanout.max_live = self.fanout.max_live().get(),
            agent.fanout.outcome = tracing::field::Empty,
            agent.fanout.ahead = tracing::field::Empty,
        )
    )]
    pub(super) async fn fanout_holds(&self, session: &AgentSession) -> Result<bool> {
        let span = tracing::Span::current();
        let Some(teammate) = self.fanout_teammate(session).await? else {
            span.record("agent.fanout.outcome", "not_held");
            return Ok(false);
        };
        match self.fanout.claim(&teammate, session.id).await? {
            SlotClaim::Running => {
                span.record("agent.fanout.outcome", "running");
                Ok(false)
            }
            SlotClaim::Waiting { ahead } => {
                span.record("agent.fanout.outcome", "waiting");
                span.record("agent.fanout.ahead", ahead);
                tracing::info!(
                    agent.session.id = %session.id,
                    ahead,
                    "a session in a teammate's chain waits for a fan-out slot"
                );
                Ok(true)
            }
        }
    }

    /// Give back the slot, or the place in line, of a session with nothing
    /// left to run.
    pub(super) async fn release_fanout_slot(&self, session: &AgentSession) -> Result<()> {
        if self.fanout_teammate(session).await?.is_some() {
            self.fanout.release(session.id).await?;
        }
        Ok(())
    }

    /// Give back a slot the session claimed but could not run a turn in,
    /// keeping any place in line.
    pub(super) async fn give_back_fanout_slot(&self, session: &AgentSession) -> Result<()> {
        if self.fanout_teammate(session).await?.is_some() {
            self.fanout.give_back(session.id).await?;
        }
        Ok(())
    }
}
