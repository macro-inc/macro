//! The service test bench: the real orchestrator over the real session
//! service, with in-memory persistence, mock containers, a fake agent and a
//! recording announcer. The service's own tests and the family's
//! database-backed tests share it.

use crate::error::HarnessError;
use crate::external_replies::*;
use crate::model::AgentKind;
use crate::model::AgentRuntimeConfig;
use crate::model::AnnounceOrigin;
use crate::model::CommandOutcome;
use crate::model::DeliverAction;
use crate::model::HarnessCommand;
use crate::model::HarnessDefaults;
use crate::model::MentionOrigin;
use crate::model::OpenSession;
use crate::model::PromptPeople;
use crate::model::SessionDefaults;
use crate::model::SessionOrigin;
use crate::model::SessionRepository;
use crate::ports::AgentPromptComposer;
use crate::ports::MessagePromptContext;
use crate::ports::NoPeers;
use crate::runtime_registry::RuntimeRegistry;
use crate::service::AgentHarnessService;
use crate::testing::helpers::agent::FakeAgent;
use crate::testing::helpers::announcer::AnnouncerMock;
use crate::testing::helpers::containers::ContainerMock;
use crate::testing::helpers::containers::ContainerSender;
use crate::testing::helpers::containers::MockContainerManager;
use crate::testing::helpers::egress::EgressProvisionerMock;
use crate::testing::helpers::notifier::NotifierMock;
use agent_client_protocol::RawJsonRpcMessage;
use agent_client_protocol::schema::v1::ClientRequest;
use agent_client_protocol::schema::v1::ContentBlock;
use agent_client_protocol::schema::v1::InitializeResponse;
use agent_client_protocol::schema::v1::NewSessionResponse;
use agent_fold_core::model::TurnSignal;
use agent_fold_core::service::FoldedMessageService;
use agent_runtime_protocol_core::action::AgentAction;
use agent_runtime_protocol_core::action::AgentActionId;
use agent_session_core::PROTOCOL_VERSION;
use agent_session_core::events::AgentSessionLifecycleEvent;
use agent_session_core::model::AgentMcpServers;
use agent_session_core::model::AgentSessionId;
use agent_session_core::model::ReplicaId;
use agent_session_core::ports::NoOpAgentSessionNameGenerator;
use agent_session_core::ports::NoOpTurnObserver;
use agent_session_core::ports::OpenExternalAgentSession;
use agent_session_core::service::AgentSessionServiceImpl;
use agent_session_core::session::StopReason;
use agent_session_core::testing::InMemoryAgentSessionRepo;
use agent_session_core::testing::RecordingLifecyclePublisher;
use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use messages_core::models::MessageParent;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use tokio::sync::mpsc;
use trigger_context::ChannelType;
use trigger_context::ContextPerson;
use trigger_context::DiscussionContext;
use trigger_context::DiscussionSurface;
use trigger_context::ReplyTarget;
use trigger_context::TriggerContext;

/// Funding that admits all session work and knows no keys.
pub fn admitting_funding() -> agent_api_keys_core::SessionFunding {
    agent_api_keys_core::SessionFunding::new(
        Arc::new(agent_api_keys_core::NoAgentKeys),
        Arc::new(ai_billing_core::DisabledAiAdmissionService),
    )
}

pub fn sender() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("asker@example.com").expect("a valid user id")
}

/// A sender whose email domain is `is_macro_staff` - the identity the
/// Daytona staff gate admits.
pub fn staff_sender() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("staff@macro.com").expect("a valid user id")
}

pub fn open_command() -> OpenSession {
    let thread_id = macro_uuid::generate_uuid_v7();
    OpenSession {
        bot_id: BotId::new_from_uuid(macro_uuid::generate_uuid_v7()),
        runtime: AgentRuntimeConfig {
            kind: AgentKind::SandboxedCoder,
            model: "agent-model".to_owned(),
            harness: "opencode".to_owned(),
            instructions: String::new(),
            mcp_servers: AgentMcpServers::OwnerConnections,
        },
        origin: SessionOrigin::Mention(MentionOrigin {
            trigger_origin: trigger_context::TriggerOrigin::Unknown,
            reply_placement: Default::default(),
            parent: MessageParent::Channel(macro_uuid::generate_uuid_v7()),
            thread_id,
            message_id: thread_id,
            // Staff: the runtime is a sandboxed coder, which opens only for
            // Macro staff whatever the bot's id.
            sender: staff_sender(),
            content: "@claude fix the failing test".to_owned(),
            attachments: vec![],
            context: Some(trigger()),
        }),
    }
}

/// Why the agent was called, as a trigger event carries it.
pub fn trigger() -> TriggerContext {
    TriggerContext::Mentioned(DiscussionContext {
        agent_request: None,
        surface: DiscussionSurface::Channel {
            id: Uuid::from_u128(0xf0),
            name: Some("eng".to_owned()),
            channel_type: ChannelType::Public,
        },
        prompt_message_id: Uuid::from_u128(0xf2),
        sender: ContextPerson {
            id: "macro|sender@example.com".to_owned(),
            name: "sender@example.com".to_owned(),
            email: Some("sender@example.com".to_owned()),
        },
        reply_target: ReplyTarget::None,
        thread: None,
        channel: Vec::new(),
    })
}

pub fn mention_origin(command: &OpenSession) -> &MentionOrigin {
    let SessionOrigin::Mention(origin) = &command.origin else {
        panic!("expected a mention");
    };
    origin
}

pub fn mention_origin_mut(command: &mut OpenSession) -> &mut MentionOrigin {
    let SessionOrigin::Mention(origin) = &mut command.origin else {
        panic!("expected a mention");
    };
    origin
}

#[derive(Clone, Default)]
pub struct PromptContextMock {
    pub unauthorized: Arc<Mutex<Option<String>>>,
    pub authorized: Arc<Mutex<Vec<(MacroUserIdStr<'static>, AnnounceOrigin)>>>,
    /// Messages deleted since they were posted.
    pub deleted: Arc<Mutex<Vec<macro_uuid::Uuid>>>,
}

impl PromptContextMock {
    pub fn unauthorized(message: &str) -> Self {
        Self {
            unauthorized: Arc::new(Mutex::new(Some(message.to_owned()))),
            ..Self::default()
        }
    }

    pub fn authorized(&self) -> Vec<(MacroUserIdStr<'static>, AnnounceOrigin)> {
        self.authorized.lock().unwrap().clone()
    }

    /// Delete a posted message: an origin naming it is no longer valid.
    pub fn delete(&self, message_id: macro_uuid::Uuid) {
        self.deleted.lock().unwrap().push(message_id);
    }
}

impl MessagePromptContext for PromptContextMock {
    async fn authorize_origin(
        &self,
        actor: &MacroUserIdStr<'static>,
        origin: &AnnounceOrigin,
    ) -> crate::error::Result<()> {
        if let Some(message) = self.unauthorized.lock().unwrap().clone() {
            return Err(HarnessError::PromptContext(rootcause::report!("{message}")));
        }
        if self.deleted.lock().unwrap().contains(&origin.message_id) {
            return Err(HarnessError::InvalidOrigin(rootcause::report!(
                "the message was deleted"
            )));
        }
        self.authorized
            .lock()
            .unwrap()
            .push((actor.clone(), origin.clone()));
        Ok(())
    }
}

pub type PromptCompositionCall = (String, Option<String>, Option<TriggerContext>);

#[derive(Clone, Default)]
pub struct PromptComposerMock {
    pub calls: Arc<Mutex<Vec<PromptCompositionCall>>>,
    pub people: Arc<Mutex<Vec<Option<PromptPeople>>>>,
    pub failure: Arc<Mutex<Option<String>>>,
}

impl PromptComposerMock {
    pub fn failing(message: &str) -> Self {
        Self {
            failure: Arc::new(Mutex::new(Some(message.to_owned()))),
            ..Default::default()
        }
    }

    pub fn calls(&self) -> Vec<PromptCompositionCall> {
        self.calls.lock().unwrap().clone()
    }

    pub fn people(&self) -> Vec<Option<PromptPeople>> {
        self.people.lock().unwrap().clone()
    }
}

impl AgentPromptComposer for PromptComposerMock {
    async fn compose(
        &self,
        prompt_markdown: &str,
        instructions: Option<&str>,
        _agent: Option<&agent_session_core::model::SessionBot>,
        people: Option<&PromptPeople>,
        context: Option<&TriggerContext>,
    ) -> crate::error::Result<String> {
        self.people.lock().unwrap().push(people.cloned());
        self.calls.lock().unwrap().push((
            prompt_markdown.to_owned(),
            instructions.map(str::to_owned),
            context.cloned(),
        ));
        if let Some(message) = self.failure.lock().unwrap().clone() {
            return Err(HarnessError::PromptComposition(rootcause::report!(
                "{message}"
            )));
        }
        Ok(if context.is_some() {
            context_prompt(prompt_markdown)
        } else {
            prompt_markdown.to_owned()
        })
    }
}

/// The orchestrator under test, over the session service it really uses.
pub type TestHarness = AgentHarnessService<
    AgentSessionServiceImpl<
        InMemoryAgentSessionRepo,
        FoldedMessageService<InMemoryAgentSessionRepo>,
        FollowersAtPublish,
    >,
    MockContainerManager,
    AnnouncerMock,
    TestConnections,
    PromptContextMock,
    PromptComposerMock,
    EgressProvisionerMock,
    RecordingLifecyclePublisher,
    NotifierMock,
>;

/// Bot-to-harness bindings for tests: every bot maps to the harness sharing
/// its uuid, so tests attach runtimes by [`harness_for_bot`].
/// Runtime access is unknown (every turn may run) until a test sets `facts`.
#[derive(Clone, Default)]
pub struct MirrorBindings {
    pub facts: Arc<Mutex<Option<crate::model::RuntimeAccessFacts>>>,
    /// Listed sessions resolved as dormant.
    pub dormant: Vec<AgentSessionId>,
    /// Every bot unbound from its harness, as when its owner takes it off a
    /// machine: no harness serves it.
    pub unbound: Arc<Mutex<bool>>,
}

impl crate::ports::HarnessBindings for MirrorBindings {
    async fn harness_for(&self, bot: BotId) -> anyhow::Result<Option<harness_id::HarnessId>> {
        if *self.unbound.lock().unwrap() {
            return Ok(None);
        }
        Ok(Some(harness_for_bot(bot)))
    }

    async fn access_facts(
        &self,
        _bot: BotId,
        _actor: Option<&macro_user_id::user_id::MacroUserIdStr<'static>>,
    ) -> anyhow::Result<Option<crate::model::RuntimeAccessFacts>> {
        Ok(self.facts.lock().unwrap().clone())
    }

    /// Mirrored too: an ACP session id that is a session's own id names it.
    async fn sessions_on_harness(
        &self,
        _harness: harness_id::HarnessId,
        acp_sessions: &[agent_client_protocol::schema::v1::SessionId],
    ) -> anyhow::Result<crate::model::ListedSessions> {
        let (dormant, live): (Vec<AgentSessionId>, Vec<AgentSessionId>) = acp_sessions
            .iter()
            .filter_map(|acp| acp.to_string().parse().ok())
            .partition(|session| self.dormant.contains(session));
        Ok(crate::model::ListedSessions {
            live,
            dormant: dormant.len(),
        })
    }
}

/// No agent has said anything about permissions: every bot runs under its
/// kind's default.
pub struct KindDefaultPolicies;

impl crate::ports::PermissionPolicySource for KindDefaultPolicies {
    async fn permission_policy(
        &self,
        bot: BotId,
    ) -> anyhow::Result<crate::model::PermissionPolicyConfig> {
        Ok(crate::model::PermissionPolicyConfig::Fixed(AgentKind::of(
            bot,
        )))
    }
}

/// No persona has chosen: every bot's turns are announced as its runtime's
/// nature says.
pub struct HarnessDefaultCodingAgents;

impl crate::ports::CodingAgentSource for HarnessDefaultCodingAgents {
    async fn coding_agent_choice(&self, _: BotId) -> anyhow::Result<Option<bool>> {
        Ok(None)
    }
}

/// Every persona made the same choice, whatever its runtime.
pub struct ChosenCodingAgents(pub bool);

impl crate::ports::CodingAgentSource for ChosenCodingAgents {
    async fn coding_agent_choice(&self, _: BotId) -> anyhow::Result<Option<bool>> {
        Ok(Some(self.0))
    }
}

pub fn harness_for_bot(bot: BotId) -> harness_id::HarnessId {
    harness_id::HarnessId::new_from_uuid(bot.as_uuid())
}

pub type TestConnections =
    crate::runtime_registry::HarnessKeyedConnections<MirrorBindings, ContainerSender>;

/// Forwards turn events to the harness, then reports them to the test.
///
/// The order is the point: `turn_ended` admits the harness's internal
/// `TurnEnded` command onto the session's FIFO worker *synchronously*, so by
/// the time the test hears the signal, anything it does next is admitted -
/// and therefore executed - after the turn end. That is what lets a test
/// answer a prompt and then act on an idle session without polling.
pub struct SignallingTurnObserver {
    pub harness: TestHarness,
    pub ended: mpsc::UnboundedSender<AgentSessionId>,
}

impl agent_session_core::ports::SessionTurnObserver for SignallingTurnObserver {
    fn signal(&self, id: AgentSessionId, signal: TurnSignal) {
        let ended = matches!(signal, TurnSignal::TurnEnded { .. });
        agent_session_core::ports::SessionTurnObserver::signal(&self.harness, id, signal);
        if ended {
            let _ = self.ended.send(id);
        }
    }

    fn session_stopped(&self, id: AgentSessionId, reason: StopReason) {
        agent_session_core::ports::SessionTurnObserver::session_stopped(&self.harness, id, reason);
    }

    fn runtime_closed(&self, id: AgentSessionId) {
        agent_session_core::ports::SessionTurnObserver::runtime_closed(&self.harness, id);
    }

    fn runtime_credential(&self, id: AgentSessionId, stale: bool) {
        agent_session_core::ports::SessionTurnObserver::runtime_credential(
            &self.harness,
            id,
            stale,
        );
    }
}

/// The test's half of [`SignallingTurnObserver`], plus the lifecycle facts
/// the harness and its session service published.
pub struct TurnSignals {
    pub ended: mpsc::UnboundedReceiver<AgentSessionId>,
    pub lifecycle: RecordingLifecyclePublisher,
    pub notifier: NotifierMock,
    pub published: FollowersAtPublish,
}

/// A session and who followed it when one of its updates was published.
type FollowersAtUpdate = (AgentSessionId, Vec<MacroUserIdStr<'static>>);

/// Session realtime that records, for each session update it publishes, who followed the session
/// at that moment: what a viewer's list re-read of the session would find.
#[derive(Clone)]
pub struct FollowersAtPublish {
    repo: InMemoryAgentSessionRepo,
    seen: Arc<Mutex<Vec<FollowersAtUpdate>>>,
}

impl FollowersAtPublish {
    pub fn new(repo: InMemoryAgentSessionRepo) -> Self {
        Self {
            repo,
            seen: Arc::default(),
        }
    }

    /// Followers of `session` at each of its updates so far, in order.
    pub fn followers_at_updates(
        &self,
        session: AgentSessionId,
    ) -> Vec<Vec<MacroUserIdStr<'static>>> {
        self.seen
            .lock()
            .expect("published updates lock")
            .iter()
            .filter(|(id, _)| *id == session)
            .map(|(_, followers)| followers.clone())
            .collect()
    }
}

impl agent_session_core::ports::AgentSessionRealtime for FollowersAtPublish {
    async fn publish(
        &self,
        _event: agent_session_core::model::LogAppended,
    ) -> Result<(), rootcause::Report> {
        Ok(())
    }

    async fn publish_updated(&self, session: AgentSessionId) -> Result<(), rootcause::Report> {
        let followers = self.repo.followers(session);
        self.seen
            .lock()
            .expect("published updates lock")
            .push((session, followers));
        Ok(())
    }
}

impl TurnSignals {
    /// Every lifecycle event published so far, in order.
    pub fn lifecycle(&self) -> Vec<AgentSessionLifecycleEvent> {
        self.lifecycle.published()
    }

    /// Wait until at least `count` lifecycle events have been published.
    pub async fn lifecycle_published(&self, count: usize) {
        self.lifecycle.wait_for_published(count).await;
    }
}

impl TurnSignals {
    /// Wait until `id`'s running turn has ended *and* the harness has been
    /// told - after this, the session is idle and the next turn-occupying
    /// action dispatches instead of queueing.
    pub async fn settled(&mut self, id: AgentSessionId) {
        loop {
            let ended = self
                .ended
                .recv()
                .await
                .expect("the turn observer outlives the test");
            if ended == id {
                return;
            }
        }
    }
}

/// Everything a test drives: the service under test and its edges.
pub type TestBench = (
    TestHarness,
    InMemoryAgentSessionRepo,
    MockContainerManager,
    AnnouncerMock,
    Arc<RuntimeRegistry<ContainerSender>>,
);

pub fn harness_with_signals(
    prompt_context: PromptContextMock,
    prompt_composer: PromptComposerMock,
) -> (TestBench, TurnSignals) {
    harness_with_policy(prompt_context, prompt_composer, KindDefaultPolicies)
}

pub fn harness_with_policy(
    prompt_context: PromptContextMock,
    prompt_composer: PromptComposerMock,
    permission_policies: impl crate::ports::PermissionPolicySource,
) -> (TestBench, TurnSignals) {
    harness_with_ports(
        prompt_context,
        prompt_composer,
        permission_policies,
        HarnessDefaultCodingAgents,
        EgressProvisionerMock::new(),
    )
}

pub fn harness_with_ports(
    prompt_context: PromptContextMock,
    prompt_composer: PromptComposerMock,
    permission_policies: impl crate::ports::PermissionPolicySource,
    coding_agents: impl crate::ports::CodingAgentSource,
    egress: EgressProvisionerMock,
) -> (TestBench, TurnSignals) {
    harness_with_ports_and_journal(
        prompt_context,
        prompt_composer,
        permission_policies,
        coding_agents,
        egress,
        None,
    )
}

pub fn harness_with_ports_and_journal(
    prompt_context: PromptContextMock,
    prompt_composer: PromptComposerMock,
    permission_policies: impl crate::ports::PermissionPolicySource,
    coding_agents: impl crate::ports::CodingAgentSource,
    egress: EgressProvisionerMock,
    journal: Option<Arc<dyn crate::conversation_turns::ConversationTurnStore>>,
) -> (TestBench, TurnSignals) {
    harness_with_journal_and_policy(
        prompt_context,
        prompt_composer,
        permission_policies,
        coding_agents,
        egress,
        journal,
        None,
        None,
        None,
        None,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "the test harness accepts independently replaceable ports"
)]
pub fn harness_with_journal_and_policy(
    prompt_context: PromptContextMock,
    prompt_composer: PromptComposerMock,
    permission_policies: impl crate::ports::PermissionPolicySource,
    coding_agents: impl crate::ports::CodingAgentSource,
    egress: EgressProvisionerMock,
    journal: Option<Arc<dyn crate::conversation_turns::ConversationTurnStore>>,
    policy: Option<Arc<dyn crate::conversations::ConversationPolicy>>,
    notifications: Option<Arc<dyn agent_session_core::notifications::NotificationStore>>,
    idle_release_flags: Option<feature_flags_core::FlagSnapshot>,
    review_origins: Option<Arc<dyn crate::owner_wakes::ReviewOrigins>>,
) -> (TestBench, TurnSignals) {
    let repo = InMemoryAgentSessionRepo::new();
    let containers = MockContainerManager::new();
    let announcer = AnnouncerMock::new();
    let runtimes = RuntimeRegistry::new();
    // Same knot as production wiring: the harness is built from the session
    // service and is also its turn observer, so the observer binds late.
    let turn_observer = Arc::new(agent_session_core::ports::LateBoundTurnObserver::new());
    // One recorder for both publishers, as in production: renames come from
    // the session service, everything else from the harness.
    let lifecycle = RecordingLifecyclePublisher::new();
    let notifier = NotifierMock::new();
    let published = FollowersAtPublish::new(repo.clone());
    let service = AgentHarnessService::new(
        policy,
        AgentSessionServiceImpl::new(
            repo.clone(),
            FoldedMessageService::new(repo.clone()),
            published.clone(),
            NoOpAgentSessionNameGenerator,
            turn_observer.clone(),
            Arc::new(lifecycle.clone()),
            ReplicaId::mint(),
        ),
        containers.clone(),
        announcer.clone(),
        TestConnections::new(MirrorBindings::default(), Arc::clone(&runtimes)),
        prompt_context,
        prompt_composer,
        egress,
        NoPeers,
        permission_policies,
        coding_agents,
        HarnessDefaults::new(SessionDefaults {
            bot_id: BotId::TEST_A,
            model: "claude".to_owned(),
            harness: "opencode".to_owned(),
            repo_url: SessionRepository::parse("https://github.com/macro-inc/macro"),
        })
        .with_bot(
            bot_id::CODEX_BOT_ID,
            SessionDefaults {
                bot_id: bot_id::CODEX_BOT_ID,
                model: String::new(),
                harness: "codex-cloud".into(),
                repo_url: None,
            },
        ),
        lifecycle.clone(),
        crate::pending::PendingCommands::new(),
        notifier.clone(),
    )
    .with_session_funding(admitting_funding());
    let service = match journal {
        Some(journal) => service.with_conversation_turns(journal),
        None => service,
    };
    let service = match notifications {
        Some(store) => service.with_notifications(store),
        None => service,
    };
    let service = match review_origins {
        Some(origins) => service.with_review_origins(origins),
        None => service,
    };
    let service = service.with_idle_release_flags(idle_release_flags.map(SnapshotFlags));
    let (ended, ended_rx) = mpsc::unbounded_channel();
    turn_observer.bind(SignallingTurnObserver {
        harness: service.clone(),
        ended,
    });
    (
        (service, repo, containers, announcer, runtimes),
        TurnSignals {
            ended: ended_rx,
            lifecycle,
            notifier,
            published,
        },
    )
}

pub fn harness_with_edges(
    prompt_context: PromptContextMock,
    prompt_composer: PromptComposerMock,
) -> TestBench {
    // Dropping the receiver is fine: sends to a closed channel are ignored,
    // and a test that never waits on turns does not need the signal.
    let (bench, _signals) = harness_with_signals(prompt_context, prompt_composer);
    bench
}

pub fn harness_with_context(prompt_context: PromptContextMock) -> TestBench {
    harness_with_edges(prompt_context, PromptComposerMock::default())
}

pub fn harness() -> TestBench {
    harness_with_context(PromptContextMock::default())
}

/// A second replica on the same durable store — a process restart.
pub fn harness_sharing_repo(repo: InMemoryAgentSessionRepo) -> TestHarness {
    harness_sharing_repo_with_bindings(repo, MirrorBindings::default())
}

pub fn harness_sharing_repo_with_bindings(
    repo: InMemoryAgentSessionRepo,
    bindings: MirrorBindings,
) -> TestHarness {
    harness_with_bindings_and_runtimes(repo, bindings, RuntimeRegistry::new())
}

/// [`harness_sharing_repo_with_bindings`] over a registry the test attaches
/// runtimes to.
pub fn harness_with_bindings_and_runtimes(
    repo: InMemoryAgentSessionRepo,
    bindings: MirrorBindings,
    runtimes: Arc<RuntimeRegistry<ContainerSender>>,
) -> TestHarness {
    let turn_observer = Arc::new(agent_session_core::ports::LateBoundTurnObserver::new());
    let lifecycle = RecordingLifecyclePublisher::new();
    let service = AgentHarnessService::new(
        None,
        AgentSessionServiceImpl::new(
            repo.clone(),
            FoldedMessageService::new(repo.clone()),
            FollowersAtPublish::new(repo),
            NoOpAgentSessionNameGenerator,
            turn_observer.clone(),
            Arc::new(lifecycle),
            ReplicaId::mint(),
        ),
        MockContainerManager::new(),
        AnnouncerMock::new(),
        TestConnections::new(bindings, Arc::clone(&runtimes)),
        PromptContextMock::default(),
        PromptComposerMock::default(),
        EgressProvisionerMock::new(),
        NoPeers,
        KindDefaultPolicies,
        HarnessDefaultCodingAgents,
        HarnessDefaults::new(SessionDefaults {
            bot_id: BotId::TEST_A,
            model: "claude".to_owned(),
            harness: "opencode".to_owned(),
            repo_url: SessionRepository::parse("https://github.com/macro-inc/macro"),
        }),
        RecordingLifecyclePublisher::new(),
        crate::pending::PendingCommands::new(),
        NotifierMock::new(),
    )
    .with_session_funding(admitting_funding());
    turn_observer.bind(NoOpTurnObserver);
    service
}

pub fn context_prompt(original: &str) -> String {
    format!("composed: {original}")
}

/// Play the agent's half of the ACP handshake.
pub async fn complete_session_handshake(container: &ContainerMock) {
    let agent = container.agent();
    let already = agent.received_requests().len();
    container.sends_ready();
    agent.wait_for_requests(already + 1).await;
    agent.completes_initialize(InitializeResponse::new(PROTOCOL_VERSION));
    agent.wait_for_requests(already + 2).await;
    agent.opens_session(NewSessionResponse::new("acp-test"));
}

pub fn prompts(agent: &FakeAgent) -> Vec<Vec<ContentBlock>> {
    agent
        .received_requests()
        .into_iter()
        .filter_map(|request| match request {
            ClientRequest::PromptRequest(prompt) => Some(
                prompt
                    .prompt
                    .into_iter()
                    .filter(|block| {
                        !matches!(block, ContentBlock::Text(text)
                            if text.meta.as_ref().and_then(|meta| meta.get(
                                agent_runtime_protocol_core::action::INVOCATION_CONTEXT_META
                            )) == Some(&serde_json::Value::Bool(true)))
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

/// The id of the single session the manager has spawned for.
pub fn session_of(containers: &MockContainerManager) -> AgentSessionId {
    containers
        .sessions()
        .into_iter()
        .next()
        .expect("exactly one session has a container")
}

pub fn open_external_request(workspace: &str) -> OpenExternalAgentSession {
    OpenExternalAgentSession {
        origin: trigger_context::TriggerOrigin::Unknown,
        id: None,
        profile: None,
        instructions: None,
        bot_id: BotId::new_from_uuid(macro_uuid::generate_uuid_v7()),
        workspace: workspace.to_owned(),
        repo_url: None,
        owner: model_owner::Owner::User(sender()),
        thread: None,
        acp_session_id: None,
        name: None,
    }
}

/// Play the agent's half of the handshake for a session that binds lazily.
///
/// The ready event is repeated because it is the connection's, not the
/// session's: a session binds when it is prompted, and until it has, there is
/// nobody on the connection to act on being told the runtime is up.
pub async fn complete_bound_handshake(runtime: &ContainerMock) {
    let agent = runtime.agent();
    while agent.received_requests().is_empty() {
        runtime.sends_ready();
        tokio::task::yield_now().await;
    }
    agent.completes_initialize(InitializeResponse::new(PROTOCOL_VERSION));
    agent.wait_for_requests(2).await;
    agent.opens_session(NewSessionResponse::new("acp-test"));
    agent.completes_prompt().await;
}

/// Prompt a session the way the control endpoint does.
pub async fn prompt(
    service: &TestHarness,
    id: AgentSessionId,
    content: &str,
) -> Result<CommandOutcome, HarnessError> {
    service
        .execute(
            id,
            HarnessCommand::Deliver(DeliverAction::prompt(
                AgentAction::prompt(content),
                Some(sender()),
                None,
            )),
        )
        .await
}

/// A mention of a bot whose sessions the in-memory runtime serves.
pub fn chat_open_command() -> OpenSession {
    let mut command = open_command();
    command.runtime.kind = AgentKind::InMemory;
    command.runtime.harness = "macro-inmem".to_owned();
    // An in-process chat opens for anyone, so the sender is not staff.
    mention_origin_mut(&mut command).sender = sender();
    command
}

/// The agent streams one text part of its answer.
pub fn says(agent: &FakeAgent, text: &str) {
    agent.sends_raw(
        RawJsonRpcMessage::notification(
            "session/update".to_owned(),
            serde_json::json!({
                "sessionId": "acp-test",
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": text}
                }
            }),
        )
        .expect("notification params are an object"),
    );
}

/// Wait until `condition` holds; signals reach the harness asynchronously.
pub async fn eventually(what: &str, condition: impl Fn() -> bool) {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while !condition() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting until {what}"));
}

pub fn runs(agent: &FakeAgent, id: &str, status: &str, command: &str) {
    agent.sends_raw(
        RawJsonRpcMessage::notification(
            "session/update".to_owned(),
            serde_json::json!({
                "sessionId": "acp-test",
                "update": {
                    "sessionUpdate": "tool_call",
                    "toolCallId": id,
                    "title": "Bash",
                    "kind": "execute",
                    "status": status,
                    "rawInput": {"command": command}
                }
            }),
        )
        .expect("notification params are an object"),
    );
}

pub fn finishes(agent: &FakeAgent, id: &str) {
    agent.sends_raw(
        RawJsonRpcMessage::notification(
            "session/update".to_owned(),
            serde_json::json!({
                "sessionId": "acp-test",
                "update": {"sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed"}
            }),
        )
        .expect("notification params are an object"),
    );
}

pub type Key = (AgentSessionId, AgentActionId);

#[derive(Default)]
pub struct ReplyStore {
    pub rows: Mutex<HashMap<Key, ExternalReply>>,
    pub lock: Arc<tokio::sync::Mutex<()>>,
    pub fail_reserve: std::sync::atomic::AtomicBool,
}

impl ExternalReplyLease for tokio::sync::OwnedMutexGuard<()> {}

#[async_trait::async_trait]
impl ExternalReplyStore for ReplyStore {
    async fn reserve(
        &self,
        session: AgentSessionId,
        action: AgentActionId,
        target: &ExternalReplyTarget,
    ) -> agent_session_core::error::Result<()> {
        if self
            .fail_reserve
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(rootcause::report!("reservation temporarily unavailable").into());
        }
        self.rows
            .lock()
            .unwrap()
            .entry((session, action))
            .or_insert(ExternalReply {
                session_id: session,
                action_id: action,
                target: None,
                completion: None,
                created_at: chrono::Utc::now(),
                announced: false,
                finalized: false,
            })
            .target
            .get_or_insert(target.clone());
        Ok(())
    }
    async fn complete(
        &self,
        session: AgentSessionId,
        action: AgentActionId,
        completion: &ExternalReplyCompletion,
    ) -> agent_session_core::error::Result<()> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows.entry((session, action)).or_insert(ExternalReply {
            session_id: session,
            action_id: action,
            target: None,
            completion: None,
            created_at: chrono::Utc::now(),
            announced: false,
            finalized: false,
        });
        if row.completion.is_none() {
            row.completion = Some(completion.clone());
        }
        Ok(())
    }
    async fn get(
        &self,
        session: AgentSessionId,
        action: AgentActionId,
    ) -> agent_session_core::error::Result<Option<ExternalReply>> {
        Ok(self.rows.lock().unwrap().get(&(session, action)).cloned())
    }
    async fn claim(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
    ) -> agent_session_core::error::Result<Option<Box<dyn ExternalReplyLease>>> {
        Ok(self
            .lock
            .clone()
            .try_lock_owned()
            .ok()
            .map(|lease| Box::new(lease) as Box<dyn ExternalReplyLease>))
    }
    async fn mark_announced(
        &self,
        session: AgentSessionId,
        action: AgentActionId,
    ) -> agent_session_core::error::Result<()> {
        self.rows
            .lock()
            .unwrap()
            .get_mut(&(session, action))
            .unwrap()
            .announced = true;
        Ok(())
    }
    async fn finalize(
        &self,
        session: AgentSessionId,
        action: AgentActionId,
    ) -> agent_session_core::error::Result<()> {
        self.rows
            .lock()
            .unwrap()
            .get_mut(&(session, action))
            .unwrap()
            .finalized = true;
        Ok(())
    }
    async fn pending(&self, limit: u16) -> agent_session_core::error::Result<Vec<ExternalReply>> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .values()
            .filter(|row| row.target.is_some() && !row.finalized)
            .take(limit.into())
            .cloned()
            .collect())
    }
}

/// Flags that answer every user with one snapshot.
pub struct SnapshotFlags(pub feature_flags_core::FlagSnapshot);

impl feature_flags_core::FeatureFlags for SnapshotFlags {
    async fn load(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<feature_flags_core::FlagSnapshot, rootcause::Report> {
        Ok(self.0.clone())
    }
}
