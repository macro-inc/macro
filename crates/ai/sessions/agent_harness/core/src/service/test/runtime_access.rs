//! Runtime access is checked when a prompt is accepted and again when it
//! dispatches, so access removed while a prompt waits stops it too.

use super::*;
use crate::model::{ReplyOutcome, RuntimeAccessFacts};
use model_owner::Owner;

fn resident_facts(agent_owner_may_use: bool) -> RuntimeAccessFacts {
    RuntimeAccessFacts {
        runtime_name: "Studio Mac".to_owned(),
        resident: true,
        agent_owner_may_use,
        actor_may_use: Some(true),
    }
}

async fn external_session(repo: &InMemoryAgentSessionRepo) -> AgentSessionId {
    let id = AgentSessionId::new();
    agent_session_core::ports::AgentSessionRepo::create(
        repo,
        CreateAgentSessionParams {
            billing: Default::default(),
            origin: trigger_context::TriggerOrigin::Unknown,
            purpose: agent_session_core::model::SessionPurpose::Standalone,
            id,
            owner_id: Owner::User(sender()),
            bot_id: BotId::TEST_A,
            thread_id: None,
            originating_message_id: None,
            model: "model".into(),
            harness: "macrod".into(),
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

fn turn_ended() -> HarnessCommand {
    HarnessCommand::Turn(TurnSignal::TurnEnded {
        notification_noop: false,
        turn: agent_fold_core::model::TurnId(0),
        action_id: None,
        stop: agent_fold_core::model::StopReason::EndTurn,
        last_text: None,
    })
}

#[tokio::test]
async fn a_prompt_queued_before_access_was_removed_never_runs() {
    let repo = InMemoryAgentSessionRepo::new();
    let bindings = MirrorBindings::default();
    *bindings.facts.lock().unwrap() = Some(resident_facts(true));
    let service = harness_sharing_repo_with_bindings(repo.clone(), bindings.clone());
    let id = external_session(&repo).await;

    // A turn is running, so the prompt waits behind it.
    service.inner.busy.admit(id);
    let prompt = forward_message("hello");
    assert_eq!(
        service
            .execute_here(id, HarnessCommand::Deliver(prompt.clone()))
            .await
            .unwrap(),
        CommandOutcome::Queued
    );

    // The owner loses access while it waits; the running turn then ends.
    *bindings.facts.lock().unwrap() = Some(resident_facts(false));
    service.execute_here(id, turn_ended()).await.unwrap();

    assert!(
        service.inner.prompt_composer.calls().is_empty(),
        "the refused prompt was never composed for the runtime"
    );
    assert!(repo.list_queued_actions(id).await.unwrap().is_empty());
    assert!(!service.inner.busy.is_pending(id));
    let rejected = service
        .inner
        .lifecycle_publisher
        .published()
        .into_iter()
        .filter_map(|event| match event {
            AgentSessionLifecycleEvent::CommandRejected(event) => Some(event),
            AgentSessionLifecycleEvent::TurnStarted(_) => panic!("a refused prompt started a turn"),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].action_id, prompt.id);
    assert_eq!(rejected[0].failure.code, "no_runtime_access");
    assert!(!rejected[0].failure.retryable);

    // The conversation it came from hears why, once.
    let presented = service.inner.announcer.presented();
    assert_eq!(presented.len(), 1);
    assert_eq!(
        presented[0].outcome,
        Some(ReplyOutcome::Refused(
            "This agent has stopped: its owner no longer has access to Studio Mac.".to_owned()
        ))
    );
    assert_eq!(
        presented[0].parent,
        MessageParent::Channel(macro_uuid::Uuid::from_u128(0xf0))
    );
}

#[tokio::test]
async fn a_prompt_sent_after_access_was_removed_is_refused_with_the_reason() {
    let repo = InMemoryAgentSessionRepo::new();
    let bindings = MirrorBindings::default();
    *bindings.facts.lock().unwrap() = Some(resident_facts(false));
    let service = harness_sharing_repo_with_bindings(repo.clone(), bindings);
    let id = external_session(&repo).await;

    let result = service
        .execute_here(id, HarnessCommand::Deliver(forward_message("hello")))
        .await;

    assert!(matches!(
        result,
        Err(HarnessError::Session(AgentSessionError::NoRuntimeAccess(reason)))
            if reason == "This agent has stopped: its owner no longer has access to Studio Mac."
    ));
    assert!(repo.list_queued_actions(id).await.unwrap().is_empty());
    assert_eq!(service.inner.announcer.presented().len(), 1);
}

fn coding_facts(agent_owner_may_use: bool, actor_may_use: Option<bool>) -> RuntimeAccessFacts {
    RuntimeAccessFacts {
        runtime_name: "Studio Mac".to_owned(),
        resident: false,
        agent_owner_may_use,
        actor_may_use,
    }
}

const NO_ACCESS: &str =
    "You don't have access to Studio Mac, where this agent runs. Ask its owner for access.";

/// Every action that acts on the runtime for a person.
fn person_controls() -> Vec<AgentAction> {
    use agent_runtime_protocol_core::action::{ElicitationAnswer, ElicitationRequestId};
    vec![
        permission_answer("perm-1", "allow"),
        AgentAction::respond_elicitation(
            ElicitationRequestId::Number(7),
            ElicitationAnswer::Decline,
        ),
        AgentAction::set_config_option("mode", "bypassPermissions"),
        AgentAction::set_model("opus"),
    ]
}

fn control(action: AgentAction, actor: Option<MacroUserIdStr<'static>>) -> DeliverAction {
    DeliverAction::control(ControlEvent {
        action,
        action_id: None,
        actor,
        context: None,
        client: None,
        prompter: agent_session_core::model::PrompterKind::User,
    })
}

fn refused_with(result: &Result<CommandOutcome, HarnessError>, expected: &str) -> bool {
    matches!(
        result,
        Err(HarnessError::Session(AgentSessionError::NoRuntimeAccess(reason))) if reason == expected
    )
}

#[tokio::test]
async fn a_person_without_access_to_the_machine_cannot_answer_or_reconfigure_its_agent() {
    for resident in [false, true] {
        let repo = InMemoryAgentSessionRepo::new();
        let bindings = MirrorBindings::default();
        *bindings.facts.lock().unwrap() = Some(RuntimeAccessFacts {
            resident,
            ..coding_facts(true, Some(false))
        });
        let service = harness_sharing_repo_with_bindings(repo.clone(), bindings);
        let id = external_session(&repo).await;

        for action in person_controls() {
            let result = service
                .execute_here(
                    id,
                    HarnessCommand::Deliver(control(action.clone(), Some(sender()))),
                )
                .await;
            assert!(
                refused_with(&result, NO_ACCESS),
                "resident {resident}: {action:?} gave {result:?}"
            );
        }
        assert!(
            service.inner.lifecycle_publisher.published().is_empty(),
            "a refused control is the caller's to hear, not the session's"
        );
    }
}

#[tokio::test]
async fn people_with_access_and_the_harness_itself_pass_the_machine_gate() {
    let repo = InMemoryAgentSessionRepo::new();
    let bindings = MirrorBindings::default();
    let service = harness_sharing_repo_with_bindings(repo.clone(), bindings.clone());
    let id = external_session(&repo).await;

    // A person who may run on the machine.
    *bindings.facts.lock().unwrap() = Some(coding_facts(true, Some(true)));
    for action in person_controls() {
        assert_eq!(
            service
                .inner
                .runtime_refusal(id, &action, Some(&sender()))
                .await
                .unwrap(),
            None,
            "{action:?}"
        );
    }

    // The harness's own changes and system turns name nobody, and run on the
    // agent owner's access.
    *bindings.facts.lock().unwrap() = Some(coding_facts(true, None));
    for action in person_controls()
        .into_iter()
        .chain([AgentAction::prompt("a system wake")])
    {
        assert_eq!(
            service
                .inner
                .runtime_refusal(id, &action, None)
                .await
                .unwrap(),
            None,
            "{action:?}"
        );
    }

    // Stopping and compacting stay open to anyone who may edit the session.
    *bindings.facts.lock().unwrap() = Some(coding_facts(true, Some(false)));
    for action in [AgentAction::Stop, AgentAction::Compact] {
        assert_eq!(
            service
                .inner
                .runtime_refusal(id, &action, Some(&sender()))
                .await
                .unwrap(),
            None,
            "{action:?}"
        );
    }
}

#[tokio::test]
async fn a_control_acting_for_nobody_is_refused_on_a_machine() {
    let repo = InMemoryAgentSessionRepo::new();
    let bindings = MirrorBindings::default();
    *bindings.facts.lock().unwrap() = Some(coding_facts(true, None));
    let service = harness_sharing_repo_with_bindings(repo.clone(), bindings);
    let id = external_session(&repo).await;
    let personless = "This agent runs on Studio Mac, so this needs to come from a person with \
                      access to it. Send it as that person (a token that acts for them), or ask \
                      the owner of Studio Mac for access.";

    for action in person_controls()
        .into_iter()
        .chain([AgentAction::prompt("run this")])
    {
        let result = service
            .control_event(
                id,
                ControlEvent {
                    action: action.clone(),
                    action_id: None,
                    actor: None,
                    context: None,
                    client: None,
                    prompter: agent_session_core::model::PrompterKind::User,
                },
            )
            .await;
        assert!(
            matches!(&result, Err(AgentSessionError::NoRuntimeAccess(reason)) if reason == personless),
            "{action:?} gave {result:?}"
        );
    }
    assert!(repo.list_queued_actions(id).await.unwrap().is_empty());

    // Rewriting a queued prompt makes it the editor's: one acting for nobody
    // may not leave it to run on the agent owner's access.
    let edited = service
        .edit_queued_control(
            id,
            AgentActionId::mint(),
            "something else".to_owned(),
            None,
            agent_session_core::model::PrompterKind::User,
        )
        .await;
    assert!(
        matches!(&edited, Err(AgentSessionError::NoRuntimeAccess(reason)) if reason == personless),
        "{edited:?}"
    );

    // Stopping stays open.
    assert_eq!(
        service
            .inner
            .personless_refusal(id, Some(&AgentAction::Stop))
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn a_control_acting_for_nobody_still_reaches_an_agent_on_no_machine() {
    let repo = InMemoryAgentSessionRepo::new();
    // No binding: the agent runs on no registered runtime.
    let service = harness_sharing_repo_with_bindings(repo.clone(), MirrorBindings::default());
    let id = external_session(&repo).await;

    assert_eq!(
        service
            .inner
            .personless_refusal(id, Some(&AgentAction::prompt("hello")))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        service.inner.personless_refusal(id, None).await.unwrap(),
        None
    );
}

/// A session stays attached to the runtime it was served on when its agent
/// is taken off that machine. Nothing a person sends may reach that machine
/// any more: the access the gate reads is the binding's, not that runtime's.
#[tokio::test]
async fn a_session_left_on_a_machine_its_agent_was_taken_off_refuses_people() {
    use agent_client_protocol::schema::v1::LoadSessionResponse;
    use agent_session_core::connection::ListedSession;

    let repo = InMemoryAgentSessionRepo::new();
    let bindings = MirrorBindings::default();
    let runtimes = RuntimeRegistry::new();
    let service =
        harness_with_bindings_and_runtimes(repo.clone(), bindings.clone(), Arc::clone(&runtimes));
    let bot_id = BotId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let mut request = open_external_request("/srv/agent");
    request.bot_id = bot_id;
    let session = service.open_external_session(request).await.unwrap().id;
    repo.set_acp_session_id(session, SessionId::new(session.to_string()))
        .await
        .unwrap();
    let runtime = ContainerMock::default();
    runtimes.attach(harness_for_bot(bot_id), runtime.clone());
    let drive = async {
        let agent = runtime.agent();
        runtime.sends_ready();
        agent.wait_for_requests(1).await;
        agent.completes_initialize(
            InitializeResponse::new(PROTOCOL_VERSION)
                .agent_capabilities(AgentCapabilities::new().load_session(true)),
        );
        agent.wait_for_requests(2).await;
        agent.loads_session(LoadSessionResponse::new());
    };
    tokio::join!(
        service.reattach_live_sessions(
            harness_for_bot(bot_id),
            vec![ListedSession {
                id: SessionId::new(session.to_string()),
                updated_at: None,
            }],
            tracing::Span::none(),
        ),
        drive
    );
    assert!(
        service
            .inner
            .sessions
            .attached_connection(session)
            .is_some()
    );

    // Still bound: the attached runtime is the agent's.
    let answer = permission_answer("perm-1", "allow");
    assert_eq!(
        service
            .inner
            .runtime_refusal(session, &answer, Some(&sender()))
            .await
            .unwrap(),
        None
    );

    *bindings.unbound.lock().unwrap() = true;
    let moved = "This agent no longer runs on the machine this session is attached to. Start a \
                 new session with it.";
    for action in [answer, AgentAction::prompt("keep going")] {
        assert_eq!(
            service
                .inner
                .runtime_refusal(session, &action, Some(&sender()))
                .await
                .unwrap()
                .as_deref(),
            Some(moved),
            "{action:?}"
        );
    }
    assert_eq!(
        service
            .inner
            .personless_refusal(session, Some(&AgentAction::prompt("keep going")))
            .await
            .unwrap()
            .as_deref(),
        Some(moved)
    );
    // Stopping it stays open.
    assert_eq!(
        service
            .inner
            .runtime_refusal(session, &AgentAction::Stop, Some(&sender()))
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn a_resident_refuses_a_prompt_from_someone_without_access_to_its_machine() {
    let repo = InMemoryAgentSessionRepo::new();
    let bindings = MirrorBindings::default();
    *bindings.facts.lock().unwrap() = Some(RuntimeAccessFacts {
        actor_may_use: Some(false),
        ..resident_facts(true)
    });
    let service = harness_sharing_repo_with_bindings(repo.clone(), bindings);
    let id = external_session(&repo).await;

    let result = service
        .execute_here(id, HarnessCommand::Deliver(forward_message("hello")))
        .await;

    assert!(refused_with(&result, NO_ACCESS), "{result:?}");
    assert!(repo.list_queued_actions(id).await.unwrap().is_empty());
    let presented = service.inner.announcer.presented();
    assert_eq!(presented.len(), 1);
    assert_eq!(
        presented[0].outcome,
        Some(ReplyOutcome::Refused(NO_ACCESS.to_owned()))
    );
}
