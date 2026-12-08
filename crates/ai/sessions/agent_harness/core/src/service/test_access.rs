//! Test-only handles on the service's internals, for the family's
//! database-backed tests, which live outside this crate.

use super::*;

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
    AgentHarnessService<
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
    /// The commands handed to each session and not yet seen to start.
    #[doc(hidden)]
    pub fn busy_for_test(&self) -> &PendingCommands {
        &self.inner.busy
    }

    /// The sessions service the harness drives.
    #[doc(hidden)]
    pub fn sessions_for_test(&self) -> &Sessions {
        &self.inner.sessions
    }

    /// Where sessions are announced.
    #[doc(hidden)]
    pub fn announcer_for_test(&self) -> &Announcer {
        &self.inner.announcer
    }

    /// The in-memory queues of loaded sessions.
    #[doc(hidden)]
    pub fn queues_for_test(&self) -> &SessionQueues {
        &self.inner.queues
    }

    /// Forget every in-memory turn projection, as a restart does.
    #[doc(hidden)]
    pub fn clear_projections_for_test(&self) {
        self.inner.projections.clear();
    }

    /// Forget a session's open notification batch.
    #[doc(hidden)]
    pub fn forget_notification_batch_for_test(&self, session_id: AgentSessionId) {
        self.inner.notification_batches.remove(&session_id);
    }

    /// Resolve a turn's reply, as the end of that turn does.
    #[doc(hidden)]
    pub async fn resolve_reply_for_test(
        &self,
        session_id: AgentSessionId,
        turn: Option<&InFlightTurn>,
        outcome: ReplyOutcome,
    ) {
        self.inner.resolve_reply(session_id, turn, outcome).await;
    }

    /// Reject what waits on a session after an admission denial.
    #[doc(hidden)]
    pub async fn reject_waiting_on_denial_for_test(
        &self,
        session_id: AgentSessionId,
        error: &HarnessError,
    ) -> Result<()> {
        self.inner.reject_waiting_on_denial(session_id, error).await
    }
}
