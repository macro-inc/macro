//! The orchestrator behind every agent session: one service over the ports
//! in [`crate::ports`], split by concern.
//!
//! - [`queue`]: the per-session command queue and its worker, the one-turn-
//!   in-flight invariant, and routing a command to whichever replica holds
//!   the session's actor.
//! - [`open`]: creating sessions - from a mention, from the create menu, or
//!   for an external runtime - and provisioning their egress.
//! - [`deliver`]: composing a queued action with channel context and handing
//!   it to the running agent, announcing it in the channel first.
//! - [`lifecycle`]: everything after open - control events, sandbox size,
//!   turn boundaries, teardown.
//!
//! This file holds the service type itself and its public entry points.

#[cfg(test)]
mod test;

mod admission;
mod deliver;
mod external_replies;
mod fanout;
mod idle;
mod lifecycle;
mod lifecycle_events;
mod open;
mod present;
mod queue;
mod reattach;
mod session_mcp;
#[cfg(any(test, feature = "test-utils"))]
mod test_access;
mod warm;

pub use idle::IDLE_RELEASE_NO_RETRY_FLAG;

use feature_flags_core::FeatureFlags;
use futures::FutureExt as _;
use std::sync::Arc;

type NotificationDrain = futures::future::Shared<futures::future::BoxFuture<'static, ()>>;

/// Page size returned by [`agent_session_core::notifications::NotificationStore::pending_sessions`].
/// A page shorter than this reached the end of pending sessions, so the recovery
/// cursor resets to `None` instead of parking past older sessions.
const PENDING_SESSIONS_PAGE_SIZE: usize = 100;

/// Per-tick wait budget for newly enqueued recovery drains. Kept strictly below
/// the 2-second recovery interval so one blocked session cannot cause the ticker
/// (`MissedTickBehavior::Skip`) to skip ticks and double the global poll period.
const RECOVER_NOTIFICATIONS_DRAIN_BUDGET: std::time::Duration =
    std::time::Duration::from_millis(500);

use agent_runtime_protocol_core::action::{AgentAction, AgentActionId};
use agent_session_core::error::AgentSessionError;
use agent_session_core::model::SessionManagement;
use agent_session_core::model::{
    AgentMcpServers, AgentSession, AgentSessionId, AuthorKind, CreateAgentSessionParams, MessageId,
    SandboxSize,
};
use agent_session_core::ports::{
    AcceptedControl, AgentSessionLifecyclePublisher, AgentSessionNotificationRecipient,
    AgentSessionQueueChanged, ControlDisposition, ControlEvent, QueuedControl,
};
use agent_session_core::service::AgentSessionService;
use agent_session_core::session::PermissionPolicy;
use bot_id::BotId;
use dashmap::DashMap;
use dashmap::DashSet;
use dashmap::mapref::entry::Entry;
use macro_user_id::user_id::MacroUserIdStr;
use tokio::sync::{mpsc, oneshot};
use tracing::Instrument as _;
use tracing::instrument::WithSubscriber as _;
use trigger_context::TriggerContext;

use crate::error::{HarnessError, Result};
use crate::model::{
    AgentKind, AnnounceOrigin, AnnouncePrompt, CommandOutcome, DeclinedMention, DeliverAction,
    HarnessCommand, HarnessDefaults, OpenSession, PromptPeople, ReplyOutcome, ResolvedReply,
    SessionAnnouncement, SpawnContainer, ToolApprovalChange, is_macro_staff,
};
use crate::pending::PendingCommands;
use crate::ports::{
    AgentPromptComposer, AgentSessionNotifier, CodingAgentSource, CommandForwarder,
    ContainerManager, MessagePromptContext, PermissionPolicySource, RuntimeConnections,
    SandboxEgressProvisioner, SessionAnnouncer,
};
use crate::queue::{InFlightTurn, QueueError, QueuedEntry, SessionQueues};
use crate::sandbox::SandboxResizeEffect;

use self::queue::{ErasedForwarder, SessionWorkers};

/// [`PermissionPolicySource`], object-safe, erased for the same reason as
/// [`ErasedForwarder`].
trait ErasedPermissionPolicySource: Send + Sync + 'static {
    fn permission_policy<'a>(
        &'a self,
        bot: BotId,
    ) -> std::pin::Pin<
        Box<dyn Future<Output = anyhow::Result<crate::model::PermissionPolicyConfig>> + Send + 'a>,
    >;
}

impl<S: PermissionPolicySource> ErasedPermissionPolicySource for S {
    fn permission_policy<'a>(
        &'a self,
        bot: BotId,
    ) -> std::pin::Pin<
        Box<dyn Future<Output = anyhow::Result<crate::model::PermissionPolicyConfig>> + Send + 'a>,
    > {
        Box::pin(PermissionPolicySource::permission_policy(self, bot))
    }
}

/// [`CodingAgentSource`], object-safe, erased like
/// [`ErasedPermissionPolicySource`].
trait ErasedCodingAgentSource: Send + Sync + 'static {
    fn coding_agent_choice<'a>(
        &'a self,
        bot: BotId,
    ) -> std::pin::Pin<Box<dyn Future<Output = anyhow::Result<Option<bool>>> + Send + 'a>>;
}

impl<S: CodingAgentSource> ErasedCodingAgentSource for S {
    fn coding_agent_choice<'a>(
        &'a self,
        bot: BotId,
    ) -> std::pin::Pin<Box<dyn Future<Output = anyhow::Result<Option<bool>>> + Send + 'a>> {
        Box::pin(CodingAgentSource::coding_agent_choice(self, bot))
    }
}

/// How many teammates' lines one fan-out sweep wakes.
const FANOUT_SWEEP_TEAMMATES: u16 = 64;

struct AgentHarnessInner<
    Sessions,
    Containers,
    Announcer,
    Runtimes,
    PromptContext,
    PromptComposer,
    Egress,
    Lifecycle,
    Notifier,
> {
    sessions: Sessions,
    /// The only admission for session work: agent key, else allowance.
    funding: agent_api_keys_core::SessionFunding,
    /// Running slots for sessions in teammates' chains, held to a number per teammate.
    fanout: Arc<dyn crate::fanout::FanoutSlots>,
    containers: Containers,
    announcer: Announcer,
    runtimes: Runtimes,
    prompt_context: PromptContext,
    prompt_composer: PromptComposer,
    egress: Egress,
    forwarder: Box<dyn ErasedForwarder>,
    permission_policies: Box<dyn ErasedPermissionPolicySource>,
    coding_agents: Box<dyn ErasedCodingAgentSource>,
    conversations: Option<Arc<dyn crate::conversations::ConversationPolicy>>,
    conversation_turns: Option<Arc<dyn crate::conversation_turns::ConversationTurnStore>>,
    external_replies: Option<Arc<dyn crate::external_replies::ExternalReplyStore>>,
    notification_store: Option<Arc<dyn agent_session_core::notifications::NotificationStore>>,
    sibling_wakes: Option<Arc<agent_session_core::subagent_runs::SubagentTurnWatch>>,
    /// Where reviews came from, so a wake the owner's review decision caused
    /// can act for them; without it such wakes act for nobody.
    review_origins: Option<Arc<dyn crate::owner_wakes::ReviewOrigins>>,
    /// Discovery advances past busy or unreachable sessions and wraps each cycle.
    notification_cursor: tokio::sync::Mutex<Option<AgentSessionId>>,
    notification_drains:
        tokio::sync::Mutex<std::collections::HashMap<AgentSessionId, NotificationDrain>>,
    notification_batches:
        DashMap<AgentSessionId, agent_session_core::notifications::NotificationBatch>,
    notification_completions:
        DashMap<AgentSessionId, agent_session_core::notifications::NotificationOutcome>,
    /// Bounded recent completions suppress duplicate observer callbacks.
    notification_finished:
        tokio::sync::Mutex<std::collections::VecDeque<(AgentSessionId, AgentActionId)>>,
    defaults: HarnessDefaults,
    /// Turn-occupying actions waiting for their session's running turn to
    /// end. In-memory working copy; the session store is the durable source.
    queues: SessionQueues,
    /// Sessions whose durable queue has been loaded into [`Self::queues`]
    /// in this process. A restart starts empty; resume and the first local
    /// command restore from the session store.
    hydrated: DashSet<AgentSessionId>,
    /// Shared by every dial this replica serves: how many sessions may be
    /// attaching and restoring at once.
    reattach_permits: tokio::sync::Semaphore,
    /// Each harness's latest dial, cancelled when the harness dials again.
    dials: DashMap<harness_id::HarnessId, reattach::Dial>,
    /// Each harness's recent dials, which shrink a redialing harness's
    /// eager restores.
    recent_dials: reattach::RecentDials,
    /// The sessions with a command admitted and not yet resolved, and which
    /// turn it opened once dispatch names one. Marked the moment a
    /// turn-occupying action is admitted (queue.rs's `enqueue_then_dispatch`),
    /// cleared by `TurnEnded`/`SessionStopped` or on admission failure. Only
    /// ever touched from the session's own command worker, which is what
    /// serializes it against dispatch.
    ///
    /// Shared (not private to this service) so a provider's idle reaper can
    /// read it before closing a session's transport: marking on admission
    /// rather than on delivery success is what closes the gap between "a
    /// command was handed to this session" and "the runtime has visibly
    /// started a turn", which a reaper watching only the latter cannot see.
    busy: PendingCommands,
    /// Where lifecycle facts go.
    lifecycle_publisher: Lifecycle,
    /// Where the notifications a fact warrants go.
    notifier: Notifier,
    /// How a running turn's reply was last reported, keyed by session: the
    /// reply's segments as the fold reported them, for the turn's end to
    /// show. Only ever touched from the session's own command worker.
    projections: DashMap<
        AgentSessionId,
        (
            agent_fold_core::model::TurnId,
            Vec<agent_fold_core::model::ProjectedSegment>,
        ),
    >,
    /// What each running turn's agent is doing, for its typing indicator.
    typing_phases: DashMap<AgentSessionId, agent_fold_core::model::TurnPhase>,
    /// The shape each reply message was last shown with, so a report that
    /// changes nothing it shows does not rewrite it.
    presented_shapes: DashMap<macro_uuid::Uuid, Vec<crate::presenter::SegmentShape>>,
    /// How long a session's command worker waits for its next command before
    /// it releases the quiet session and exits.
    worker_idle_timeout: std::time::Duration,
    /// Whether an idle release that kept its session is tried again; `None`
    /// always retries.
    idle_release_retry: Option<Arc<dyn idle::IdleReleaseRetry>>,
}

/// One handle on the orchestrator's state, shared by the service's clones
/// and every session worker it spawns.
type SharedInner<
    Sessions,
    Containers,
    Announcer,
    Runtimes,
    PromptContext,
    PromptComposer,
    Egress,
    Lifecycle,
    Notifier,
> = Arc<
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
    >,
>;

/// Turns trigger commands into running, announced agent sessions.
pub struct AgentHarnessService<
    Sessions,
    Containers,
    Announcer,
    Runtimes,
    PromptContext,
    PromptComposer,
    Egress,
    Lifecycle,
    Notifier,
> {
    inner: SharedInner<
        Sessions,
        Containers,
        Announcer,
        Runtimes,
        PromptContext,
        PromptComposer,
        Egress,
        Lifecycle,
        Notifier,
    >,
    workers: Arc<SessionWorkers>,
    repositories: Option<Arc<dyn crate::ports::ReachableRepositories>>,
    warm_lifecycle: Option<Arc<dyn agent_session_core::warm::WarmSessionLifecycle>>,
    warm_tools: Arc<dyn agent_session_core::ports::SessionToolCatalog>,
    warm_reservations: Arc<tokio::sync::Mutex<warm::WarmReservations>>,
}

// Manual Clone impl so the port types don't need to be Clone (both fields
// are behind Arcs). A clone is another handle on the same workers and queues,
// which is what lets the service be bound as its own session services' turn
// observer.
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
> Clone
    for AgentHarnessService<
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
{
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            workers: Arc::clone(&self.workers),
            repositories: self.repositories.clone(),
            warm_lifecycle: self.warm_lifecycle.clone(),
            warm_tools: Arc::clone(&self.warm_tools),
            warm_reservations: Arc::clone(&self.warm_reservations),
        }
    }
}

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
    /// Build the orchestrator from its ports.
    ///
    /// One argument per port, however many ports there are: bundling some of
    /// them into a struct would only move the same list one level down.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        conversations: Option<Arc<dyn crate::conversations::ConversationPolicy>>,
        sessions: Sessions,
        containers: Containers,
        announcer: Announcer,
        runtimes: Runtimes,
        prompt_context: PromptContext,
        prompt_composer: PromptComposer,
        egress: Egress,
        forwarder: impl CommandForwarder,
        permission_policies: impl PermissionPolicySource,
        coding_agents: impl CodingAgentSource,
        defaults: impl Into<HarnessDefaults>,
        lifecycle_publisher: Lifecycle,
        pending: PendingCommands,
        notifier: Notifier,
    ) -> Self {
        Self {
            inner: Arc::new(AgentHarnessInner {
                sessions,
                funding: agent_api_keys_core::SessionFunding::unconfigured(),
                // Until the host sets the slot store, a session that might
                // be held fails instead of running uncapped. Tests start
                // with no teammates.
                #[cfg(not(test))]
                fanout: Arc::new(crate::fanout::UnconfiguredFanout),
                #[cfg(test)]
                fanout: Arc::new(crate::fanout::NoTeammates),
                containers,
                announcer,
                runtimes,
                prompt_context,
                prompt_composer,
                egress,
                forwarder: Box::new(forwarder),
                permission_policies: Box::new(permission_policies),
                coding_agents: Box::new(coding_agents),
                conversations,
                conversation_turns: None,
                external_replies: None,
                notification_store: None,
                sibling_wakes: None,
                review_origins: None,
                notification_cursor: tokio::sync::Mutex::new(None),
                notification_drains: Default::default(),
                notification_batches: DashMap::new(),
                notification_completions: DashMap::new(),
                notification_finished: Default::default(),
                defaults: defaults.into(),
                queues: SessionQueues::new(),
                hydrated: DashSet::new(),
                reattach_permits: tokio::sync::Semaphore::new(reattach::REATTACH_CONCURRENCY),
                dials: DashMap::new(),
                recent_dials: reattach::RecentDials::default(),
                busy: pending,
                lifecycle_publisher,
                notifier,
                projections: DashMap::new(),
                typing_phases: DashMap::new(),
                presented_shapes: DashMap::new(),
                worker_idle_timeout: queue::WORKER_IDLE_TIMEOUT,
                idle_release_retry: None,
            }),
            workers: Arc::new(DashMap::new()),
            repositories: None,
            warm_lifecycle: None,
            warm_tools: Arc::new(agent_session_core::ports::NoOpToolCatalog),
            warm_reservations: Arc::default(),
        }
    }

    /// Enable durable conversation admission and recovery before sharing this service.
    pub fn with_conversation_turns(
        mut self,
        store: Arc<dyn crate::conversation_turns::ConversationTurnStore>,
    ) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure journal before cloning the harness")
            .conversation_turns = Some(store);
        self
    }

    /// Release quiet sessions and retire their command workers after
    /// `timeout` with no command, instead of
    /// [`queue::WORKER_IDLE_TIMEOUT`]. Set before cloning the harness.
    pub fn with_worker_idle_timeout(mut self, timeout: std::time::Duration) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure the idle timeout before cloning the harness")
            .worker_idle_timeout = timeout;
        self
    }

    /// Read [`IDLE_RELEASE_NO_RETRY_FLAG`] for each session owner before an
    /// idle release that kept the session is tried again; without flags it
    /// always is. Set before cloning the harness.
    pub fn with_idle_release_flags<Flags: FeatureFlags + 'static>(
        mut self,
        flags: Option<Flags>,
    ) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure idle release flags before cloning the harness")
            .idle_release_retry = flags.map(|flags| {
            Arc::new(idle::FlaggedIdleReleaseRetry(flags)) as Arc<dyn idle::IdleReleaseRetry>
        });
        self
    }

    /// Configure durable system-event delivery before cloning the harness.
    pub fn with_notifications(
        mut self,
        store: Arc<dyn agent_session_core::notifications::NotificationStore>,
    ) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure outbox before cloning harness")
            .notification_store = Some(store);
        self
    }

    /// Enable sibling completion coalescing using the host's live turn watch.
    pub fn with_sibling_wakes(
        mut self,
        watch: Option<Arc<agent_session_core::subagent_runs::SubagentTurnWatch>>,
    ) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure sibling wake coalescing before cloning harness")
            .sibling_wakes = watch;
        self
    }

    /// Configure where reviews came from before cloning the harness, so wakes
    /// the owner's review decisions cause can act for them.
    pub fn with_review_origins(
        mut self,
        origins: Arc<dyn crate::owner_wakes::ReviewOrigins>,
    ) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure review origins before cloning harness")
            .review_origins = Some(origins);
        self
    }

    /// How many sessions have a command worker in this process right now.
    #[must_use]
    pub fn command_workers(&self) -> usize {
        self.workers.len()
    }

    /// How many sessions have their durable queue loaded in this process.
    #[must_use]
    pub fn hydrated_sessions(&self) -> usize {
        self.inner.hydrated.len()
    }

    /// Schedule an immediate, non-blocking notification drain for `session_id`
    /// without waiting for the periodic [`Self::recover_notifications`] sweep.
    ///
    /// Always enqueues onto the session's FIFO command worker (routing across
    /// replicas when needed) so a completion arriving while an earlier drain is
    /// checking a now-cleared hold still runs a fresh drain right behind it.
    pub fn wake_notifications(&self, session_id: AgentSessionId) {
        let span = tracing::info_span!(
            "agent.notification.push_wake",
            agent.session.id = %session_id,
        );
        let drain = {
            let _entered = span.enter();
            self.enqueue(session_id, HarnessCommand::DrainNotifications, true)
        };
        tokio::spawn(
            async move {
                if let Err(error) = drain.await {
                    tracing::warn!(?error, %session_id, "push notification wake will retry");
                }
            }
            .instrument(span)
            .with_current_subscriber(),
        );
    }

    /// Reconcile durable events through the same routed worker as user prompts.
    #[tracing::instrument(skip_all, err)]
    pub async fn recover_notifications(&self) -> Result<()> {
        let Some(store) = &self.inner.notification_store else {
            return Ok(());
        };
        let leases: Vec<_> = self
            .inner
            .notification_batches
            .iter()
            .map(|batch| batch.lease_id)
            .collect();
        for lease in leases {
            if let Err(error) = store.renew(lease).await {
                tracing::warn!(?error, %lease, "notification lease renewal failed");
            }
        }
        let mut cursor = self.inner.notification_cursor.lock().await;
        let mut sessions = store.pending_sessions(*cursor).await?;
        if sessions.is_empty() && cursor.is_some() {
            sessions = store.pending_sessions(None).await?;
        }
        // Only keep a pagination cursor after a full page. Parking the cursor
        // at the end of a partial page skips older pending sessions whenever a
        // newer UUIDv7 session appears on the next tick.
        *cursor = if sessions.len() >= PENDING_SESSIONS_PAGE_SIZE {
            sessions.last().copied()
        } else {
            None
        };
        drop(cursor);
        sessions.extend(
            self.inner
                .notification_completions
                .iter()
                .map(|entry| *entry.key()),
        );
        sessions.extend(
            self.inner
                .notification_batches
                .iter()
                .map(|entry| *entry.key()),
        );
        sessions.sort_by_key(AgentSessionId::as_uuid);
        sessions.dedup();
        // The command worker keeps running when the recovery budget expires.
        // Non-blockingly reap drains whose workers already finished, retain any
        // still-blocked ones without queueing duplicates, and only await drains
        // newly enqueued on this tick so a single slow session cannot stall
        // every subsequent tick for the full budget.
        let mut drains = self.inner.notification_drains.lock().await;
        drains.retain(|_, drain| drain.clone().now_or_never().is_none());
        let mut newly_started = Vec::new();
        for session in sessions {
            if let std::collections::hash_map::Entry::Vacant(vacant) = drains.entry(session) {
                let drain = self.enqueue(session, HarnessCommand::DrainNotifications, true);
                let shared = async move {
                    if let Err(error) = drain.await {
                        tracing::warn!(?error, %session, "system event delivery will retry");
                    }
                }
                .boxed()
                .shared();
                newly_started.push(shared.clone());
                vacant.insert(shared);
            }
        }
        drop(drains);
        if !newly_started.is_empty() {
            let _ = tokio::time::timeout(
                RECOVER_NOTIFICATIONS_DRAIN_BUDGET,
                futures::future::join_all(newly_started),
            )
            .await;
        }
        Ok(())
    }

    /// Save a conversation message before acknowledging its broker event. Returns its
    /// original segment and payload when the source message was already seen.
    ///
    /// `None` is a message no attempt can ever admit: its conversation was
    /// deleted, or its sender may not prompt it. The caller acknowledges it
    /// instead of having the broker redeliver it forever. A context that
    /// another replica is changing is waited out; only one that stays busy is
    /// an error.
    pub async fn admit_conversation_message(
        &self,
        session: AgentSessionId,
        command: OpenSession,
    ) -> Result<Option<(AgentSessionId, OpenSession)>> {
        match self.journal_conversation_message(session, command).await {
            Err(HarnessError::Session(AgentSessionError::Forbidden)) => Ok(None),
            admitted => admitted.map(Some),
        }
    }

    async fn journal_conversation_message(
        &self,
        session: AgentSessionId,
        command: OpenSession,
    ) -> Result<(AgentSessionId, OpenSession)> {
        let origin = command.origin.announcement();
        if origin.reply_placement != crate::model::ReplyPlacement::Timeline {
            return Err(AgentSessionError::Forbidden.into());
        }
        if let Some(policy) = &self.inner.conversations
            && !policy
                .validate_binding(session, command.bot_id, Some(command.origin.actor()))
                .await?
        {
            return Err(AgentSessionError::Forbidden.into());
        }
        let Some(store) = &self.inner.conversation_turns else {
            return Ok((session, command));
        };
        let messages_core::models::MessageParent::Channel(channel) = origin.parent else {
            return Err(AgentSessionError::Forbidden.into());
        };
        if let Some(record) = store.get(origin.message_id, command.bot_id).await? {
            if record.channel_id != channel {
                return Err(AgentSessionError::Forbidden.into());
            }
            return Ok((record.session_id, record.command));
        }
        // An event can have reserved its segment before the user pressed Start
        // fresh. Serialize first admission with reset and select the current
        // segment again; replays above always retain their original identity.
        // The context lease is also taken by every claim and retry of the
        // session, each a few queries long, so a busy lease is waited out.
        let mut backoff = std::time::Duration::from_millis(50);
        for _ in 0..8 {
            let current = match &self.inner.conversations {
                Some(policy) => policy.current_context(session).await?,
                None => session,
            };
            let Some(_lease) = store.claim_context(current).await? else {
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(std::time::Duration::from_secs(1));
                continue;
            };
            if let Some(policy) = &self.inner.conversations
                && policy.current_context(session).await? != current
            {
                continue;
            }
            let record = store.admit(current, channel, command).await?;
            return Ok((record.session_id, record.command));
        }
        Err(AgentSessionError::RuntimeUnavailable(
            "conversation context stayed busy; retry admission",
        )
        .into())
    }

    /// Reconcile journaled work after process loss. Only undispatched prompts
    /// may run automatically; ambiguous attempts are marked interrupted.
    pub async fn recover_conversations(&self) -> Result<()> {
        let Some(store) = &self.inner.conversation_turns else {
            return Ok(());
        };
        for record in store.running(100).await? {
            let management = self.inner.sessions.management(record.session_id).await?;
            if matches!(management, SessionManagement::Unmanaged)
                || (matches!(management, SessionManagement::Ours)
                    && !self.inner.busy.is_pending(record.session_id))
            {
                store
                    .finish(
                        record.action_id,
                        crate::conversation_turns::ConversationTurnState::Interrupted,
                        ReplyOutcome::Failed,
                    )
                    .await?;
                tracing::warn!(session_id = %record.session_id, action_id = %record.action_id, "conversation turn interrupted; explicit retry required");
            }
        }
        for record in store.pending_replies(100).await? {
            let Some(outcome) = record.outcome else {
                continue;
            };
            if let Some(turn) = &record.in_flight {
                self.inner
                    .resolve_reply(record.session_id, Some(turn), outcome)
                    .await;
            } else {
                store.finalize_reply(record.action_id, &outcome).await?;
            }
        }
        let pending = store.pending(50).await?;
        let work: Vec<_> = pending
            .into_iter()
            .map(|record| {
                self.execute(
                    record.session_id,
                    HarnessCommand::ConversationMessage(record.command),
                )
            })
            .collect();
        for result in futures::future::join_all(work).await {
            if let Err(error) = result {
                tracing::warn!(
                    ?error,
                    "durable conversation recovery could not dispatch a queued prompt"
                );
            }
        }
        Ok(())
    }

    /// Fund session work with `funding`: an agent's own usable key, else the
    /// owner's allowance, whenever a session opens or accepts a turn. Until
    /// it is set, Macro-funded work is unavailable. Configure before sharing
    /// the harness.
    pub fn with_session_funding(mut self, funding: agent_api_keys_core::SessionFunding) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure session funding before sharing the harness")
            .funding = funding;
        self
    }

    /// Hold the sessions caused in each agent teammate's chain to a number
    /// running at once. Required: until it is set, every session that might
    /// be held fails to dispatch. Configure before sharing the harness.
    pub fn with_fanout(mut self, fanout: Arc<dyn crate::fanout::FanoutSlots>) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure fan-out slots before sharing the harness")
            .fanout = fanout;
        self
    }

    /// Wake the sessions waiting for a fan-out slot: for each teammate with
    /// a line, the oldest waiters its free slots can take. Each wake is a
    /// command on that session's own worker, wherever it is managed, which
    /// claims a slot again before dispatching; one that finds no slot free
    /// stays where it was in line. One teammate's failure is logged and the
    /// rest are still woken. The host runs this every few seconds.
    #[tracing::instrument(
        name = "agent.fanout.sweep",
        err,
        skip(self),
        fields(
            agent.fanout.teammates = tracing::field::Empty,
            agent.fanout.woken = tracing::field::Empty,
            agent.fanout.failed = tracing::field::Empty,
        )
    )]
    pub async fn wake_waiting_sessions(&self) -> Result<()> {
        let fanout = &self.inner.fanout;
        let teammates = fanout.waiting_teammates(FANOUT_SWEEP_TEAMMATES).await?;
        let mut woken = 0_usize;
        let mut failed = 0_usize;
        for teammate in &teammates {
            let sessions = match fanout.wakeable(teammate).await {
                Ok(sessions) => sessions,
                Err(error) => {
                    failed += 1;
                    tracing::warn!(?error, "failed to read a teammate's fan-out line");
                    continue;
                }
            };
            for session in sessions {
                woken += 1;
                let wake = self.enqueue(session, HarnessCommand::DispatchWaiting, true);
                tokio::spawn(
                    async move {
                        if let Err(error) = wake.await {
                            tracing::warn!(?error, %session, "a fan-out wake will be retried");
                        }
                    }
                    .in_current_span(),
                );
            }
        }
        let span = tracing::Span::current();
        span.record("agent.fanout.teammates", teammates.len());
        span.record("agent.fanout.woken", woken);
        span.record("agent.fanout.failed", failed);
        Ok(())
    }

    /// Enable explicit repository choices, authorized against the owner's reachable repositories.
    pub fn with_repositories(
        mut self,
        repositories: Arc<dyn crate::ports::ReachableRepositories>,
    ) -> Self {
        self.repositories = Some(repositories);
        self
    }

    /// Queue one command behind any work already running for its session.
    ///
    /// Queue admission happens synchronously so callers can spawn the returned
    /// completion future without reordering commands. It is also where the
    /// caller's span is captured: the returned future only awaits a oneshot, so
    /// the span has to travel with the command to reach the work itself.
    pub fn execute(
        &self,
        session_id: AgentSessionId,
        command: HarnessCommand,
    ) -> impl Future<Output = Result<CommandOutcome>> + Send + 'static {
        self.enqueue(session_id, command, true)
    }

    /// [`execute`](Self::execute), without resolving which replica manages
    /// the session first.
    ///
    /// The entry point for commands received *as* forwards: the sender
    /// already resolved management to this replica, and re-resolving here is
    /// what could bounce a command between two replicas whose lease views
    /// momentarily differ. Forwarding is single-hop; this is the second hop's
    /// half of that contract.
    pub fn execute_here(
        &self,
        session_id: AgentSessionId,
        command: HarnessCommand,
    ) -> impl Future<Output = Result<CommandOutcome>> + Send + 'static {
        self.enqueue(session_id, command, false)
    }

    /// Post the announcement for a prompt an external runtime delivers.
    ///
    /// The follow-up-mention half of the external split: the runtime sends
    /// the prompt through the control endpoint, and the observed trigger
    /// event lands here to post the magic chip the replies render into.
    /// Needs only the session row - a chip must post even while the runtime
    /// is disconnected, anchoring whatever reply eventually comes.
    #[tracing::instrument(err, skip(self, prompt), fields(%session_id))]
    pub async fn announce_external_prompt(
        &self,
        session_id: AgentSessionId,
        prompt: AnnouncePrompt,
    ) -> Result<()> {
        self.inner
            .prompt_context
            .authorize_origin(&prompt.sender, &prompt.origin)
            .await?;
        // Re-read rather than trusted: the row is what vouches that the
        // trigger's session and bot actually belong together.
        let session = self.inner.sessions.get_session(session_id).await?;
        if session.bot_id != prompt.bot_id {
            tracing::warn!(
                %session_id,
                event_bot = %prompt.bot_id,
                session_bot = %session.bot_id,
                "dropping an announce whose bot does not own the session"
            );
            return Ok(());
        }

        let persona = self.inner.reply_persona(&session).await?;
        if !persona.is_coding && self.inner.external_replies.is_some() {
            return self
                .inner
                .announce_external_reply(session_id, prompt.origin, prompt.sender)
                .await;
        }
        self.inner
            .announcer
            .announce(SessionAnnouncement {
                reply_message_id: None,
                reply_placement: prompt.origin.reply_placement,
                reuse_origin_message: false,
                session_id,
                bot_id: session.bot_id,
                is_coding: persona.is_coding,
                origin_parent: prompt.origin.parent,
                origin_thread_id: prompt.origin.thread_id,
                origin_message_id: prompt.origin.message_id,
                prompted_message_id: self
                    .inner
                    .sessions
                    .next_prompt_message_id(session_id, None)
                    .await?,
                prompted_content: prompt.content,
                triggered_by: prompt.sender,
            })
            .await
            // The external runtime drives this turn itself; there is no
            // in-flight record here to remember the chip in.
            .map(drop)
    }
}

/// The receiving half of command forwarding, called by the command-bus
/// consumer and implemented by the harness as [`AgentHarnessService::execute_here`].
pub trait ForwardedCommands: Send + Sync + 'static {
    /// Run a command the transport has targeted to this replica.
    fn execute_forwarded(
        &self,
        session_id: AgentSessionId,
        command: HarnessCommand,
    ) -> impl Future<Output = Result<CommandOutcome>> + Send;
}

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
> ForwardedCommands
    for AgentHarnessService<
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
    async fn execute_forwarded(
        &self,
        session_id: AgentSessionId,
        command: HarnessCommand,
    ) -> Result<CommandOutcome> {
        self.execute_here(session_id, command).await
    }
}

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
> agent_session_core::notifications::NotificationWakeTrigger
    for AgentHarnessService<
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
    fn wake(&self, session: AgentSessionId) {
        self.wake_notifications(session);
    }
}

/// Collapse a harness failure back into the session vocabulary the port speaks.
///
/// A harness error that started life as a session error is unwrapped rather
/// than re-wrapped, so a caller still sees `Disconnected` as `Disconnected`.
fn into_session_error(error: HarnessError) -> AgentSessionError {
    match error {
        HarnessError::Session(error) => error,
        HarnessError::Admission(error) => AgentSessionError::Admission(error),
        HarnessError::Disconnected(session) => AgentSessionError::Disconnected(session),
        HarnessError::NotOwner(session) => AgentSessionError::ManagedElsewhere(session),
        HarnessError::Handshake(reason) => AgentSessionError::Handshake(reason),
        other => AgentSessionError::Unknown(anyhow::anyhow!(other)),
    }
}
