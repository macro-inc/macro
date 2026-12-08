use super::*;
use crate::fanout::{FanoutSlots, MaxLiveFanout, SlotClaim};
use model_owner::Owner;
use trigger_context::TriggerOrigin;
use trigger_context::origin::{AgentActor, Caller, Lineage};

/// Slots that answer each claim as told, and record who claimed. `sender()`
/// is a teammate unless told otherwise.
struct ScriptedSlots {
    teammate: bool,
    claim: Mutex<SlotClaim>,
    claims: Mutex<Vec<AgentSessionId>>,
    released: Mutex<Vec<AgentSessionId>>,
    given_back: Mutex<Vec<AgentSessionId>>,
}

impl ScriptedSlots {
    fn answering(claim: SlotClaim) -> Arc<Self> {
        Arc::new(Self {
            teammate: true,
            claim: Mutex::new(claim),
            claims: Mutex::default(),
            released: Mutex::default(),
            given_back: Mutex::default(),
        })
    }

    fn without_teammates() -> Arc<Self> {
        Arc::new(Self {
            teammate: false,
            claim: Mutex::new(SlotClaim::Waiting { ahead: 0 }),
            claims: Mutex::default(),
            released: Mutex::default(),
            given_back: Mutex::default(),
        })
    }
}

#[async_trait::async_trait]
impl FanoutSlots for ScriptedSlots {
    async fn is_teammate(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> agent_session_core::error::Result<bool> {
        Ok(self.teammate)
    }

    async fn claim(
        &self,
        _: &MacroUserIdStr<'static>,
        session: AgentSessionId,
    ) -> agent_session_core::error::Result<SlotClaim> {
        self.claims.lock().unwrap().push(session);
        Ok(*self.claim.lock().unwrap())
    }

    async fn release(&self, session: AgentSessionId) -> agent_session_core::error::Result<()> {
        self.released.lock().unwrap().push(session);
        Ok(())
    }

    async fn give_back(&self, session: AgentSessionId) -> agent_session_core::error::Result<()> {
        self.given_back.lock().unwrap().push(session);
        Ok(())
    }

    async fn wakeable(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> agent_session_core::error::Result<Vec<AgentSessionId>> {
        Ok(Vec::new())
    }

    async fn waiting_teammates(
        &self,
        _: u16,
    ) -> agent_session_core::error::Result<Vec<MacroUserIdStr<'static>>> {
        Ok(Vec::new())
    }

    fn max_live(&self) -> MaxLiveFanout {
        MaxLiveFanout::new(std::num::NonZeroU16::new(3).unwrap())
    }
}

async fn session(repo: &InMemoryAgentSessionRepo, origin: TriggerOrigin) -> AgentSessionId {
    let id = AgentSessionId::new();
    agent_session_core::ports::AgentSessionRepo::create(
        repo,
        CreateAgentSessionParams {
            cascade: None,
            billing: Default::default(),
            origin,
            purpose: agent_session_core::model::SessionPurpose::Standalone,
            id,
            owner_id: Owner::User(sender()),
            bot_id: BotId::TEST_A,
            thread_id: None,
            originating_message_id: None,
            model: "model".into(),
            harness: "macro-inmem".into(),
            repo_url: None,
            repo_branch: None,
            workspace: "/workspace".into(),
            sandbox_size: SandboxSize::Default,
            instructions: None,
            mcp_servers: AgentMcpServers::OwnerConnections,
            egress_token_hash: None,
        },
    )
    .await
    .unwrap();
    id
}

fn assigned_by_an_agent_for_the_teammate() -> TriggerOrigin {
    TriggerOrigin::TaskAssigned {
        by: Caller::Agent(AgentActor {
            bot: BotId::TEST_B,
            on_behalf_of: sender(),
            lineage: Lineage::Unattributed,
        }),
        task: "task-1".to_owned(),
    }
}

fn prompt() -> DeliverAction {
    DeliverAction {
        id: AgentActionId::mint(),
        action: AgentAction::prompt("work on the task"),
        actor: Some(sender()),
        announce: None,
        context: None,
        client: None,
        prompter: agent_session_core::model::PrompterKind::User,
        cascade: None,
    }
}

#[tokio::test]
async fn a_session_in_a_teammate_s_chain_waits_for_a_slot_and_runs_when_woken() {
    let repo = InMemoryAgentSessionRepo::new();
    let slots = ScriptedSlots::answering(SlotClaim::Waiting { ahead: 2 });
    let service = harness_sharing_repo(repo.clone()).with_fanout(slots.clone());
    let id = session(&repo, assigned_by_an_agent_for_the_teammate()).await;

    let outcome = service
        .execute_here(id, HarnessCommand::Deliver(prompt()))
        .await
        .unwrap();

    assert!(matches!(outcome, CommandOutcome::Queued));
    assert_eq!(repo.list_queued_actions(id).await.unwrap().len(), 1);
    assert!(!service.inner.busy.is_pending(id));
    assert_eq!(*slots.claims.lock().unwrap(), [id]);

    // Woken with a slot free, the prompt goes past the gate to the runtime,
    // which this bench never spawned: reaching it is what shows it ran.
    *slots.claim.lock().unwrap() = SlotClaim::Running;
    let woken = service
        .execute_here(id, HarnessCommand::DispatchWaiting)
        .await;

    assert!(matches!(woken, Err(HarnessError::Container(_))));
    assert_eq!(*slots.claims.lock().unwrap(), [id, id]);
    // The turn could not start, so the slot goes back; the session is not
    // dropped from the line as if it had nothing left to run.
    assert_eq!(*slots.given_back.lock().unwrap(), [id]);
    assert!(slots.released.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_session_a_teammate_asked_for_directly_never_asks_for_a_slot() {
    let repo = InMemoryAgentSessionRepo::new();
    let slots = ScriptedSlots::answering(SlotClaim::Waiting { ahead: 0 });
    let service = harness_sharing_repo(repo.clone()).with_fanout(slots.clone());
    let id = session(&repo, TriggerOrigin::Requested { by: sender() }).await;

    // Straight to the runtime, which this bench never spawned.
    let delivered = service
        .execute_here(id, HarnessCommand::Deliver(prompt()))
        .await;

    assert!(matches!(delivered, Err(HarnessError::Container(_))));
    assert!(slots.claims.lock().unwrap().is_empty());
    assert!(slots.released.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_session_in_a_chain_a_person_started_never_asks_for_a_slot() {
    let repo = InMemoryAgentSessionRepo::new();
    let slots = ScriptedSlots::without_teammates();
    let service = harness_sharing_repo(repo.clone()).with_fanout(slots.clone());
    let id = session(&repo, assigned_by_an_agent_for_the_teammate()).await;

    let delivered = service
        .execute_here(id, HarnessCommand::Deliver(prompt()))
        .await;

    assert!(matches!(delivered, Err(HarnessError::Container(_))));
    assert!(slots.claims.lock().unwrap().is_empty());
}
