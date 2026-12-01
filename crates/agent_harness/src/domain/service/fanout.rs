//! The fan-out cap at dispatch: a turn of a session an agent opened runs only
//! while its person holds fewer than the cap of such sessions running.
//! Otherwise it stays in the session's durable queue until the sweep
//! (`AgentHarnessService::wake_waiting_sessions`) finds a slot free for it.

use super::*;
use crate::domain::fanout::SlotClaim;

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
    /// The person whose cap a session's turns count against: its owner,
    /// when an agent opened it. Sessions a person or a routine opened, and
    /// sessions no person owns, are never held.
    pub(super) fn fanout_user(session: &AgentSession) -> Option<&MacroUserIdStr<'static>> {
        if !session.origin.opened_by_agent() {
            return None;
        }
        session.owner_id.as_user()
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
        let Some(user) = Self::fanout_user(session) else {
            return Ok(false);
        };
        let span = tracing::Span::current();
        match self.fanout.claim(user, session.id).await? {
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
                    "an agent-opened session waits for a fan-out slot"
                );
                Ok(true)
            }
        }
    }

    /// Give back the slot, or the place in line, of a session with nothing
    /// left to run.
    pub(super) async fn release_fanout_slot(&self, session: &AgentSession) -> Result<()> {
        if Self::fanout_user(session).is_some() {
            self.fanout.release(session.id).await?;
        }
        Ok(())
    }

    /// Give back a slot the session claimed but could not run a turn in,
    /// keeping any place in line.
    pub(super) async fn give_back_fanout_slot(&self, session: &AgentSession) -> Result<()> {
        if Self::fanout_user(session).is_some() {
            self.fanout.give_back(session.id).await?;
        }
        Ok(())
    }
}
