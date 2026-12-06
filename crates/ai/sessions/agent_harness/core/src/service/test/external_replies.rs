use super::*;
use crate::external_replies::*;
use crate::model::{AnnouncePrompt, ReplyOutcome};
use agent_fold_core::model::{StopReason, TurnId};

#[tokio::test]
async fn rejected_reply_admission_never_claims_a_lease_and_recovery_keeps_the_message_id() {
    let store = Arc::new(ReplyStore::default());
    let mut service =
        harness_sharing_repo(InMemoryAgentSessionRepo::new()).with_external_replies(store.clone());
    Arc::get_mut(&mut service.inner).unwrap().coding_agents = Box::new(ChosenCodingAgents(false));
    let session = service
        .open_external_session(open_external_request("/workspace"))
        .await
        .unwrap();
    let source = macro_uuid::generate_uuid_v7();
    let action = AgentActionId::from_uuid(source);
    service
        .announce_external_prompt(
            session.id,
            AnnouncePrompt {
                bot_id: session.bot_id,
                origin: AnnounceOrigin {
                    reuse_origin_message: false,
                    reply_placement: Default::default(),
                    parent: MessageParent::Channel(Uuid::from_u128(100)),
                    thread_id: source,
                    message_id: source,
                },
                content: "hello".into(),
                sender: sender(),
            },
        )
        .await
        .unwrap();
    let original = service.inner.announcer.announced_messages()[0].message_id;
    store
        .complete(
            session.id,
            action,
            &ExternalReplyCompletion {
                turn: TurnId(0),
                outcome: ReplyOutcome::Cancelled,
            },
        )
        .await
        .unwrap();
    let claims = store.claims.load(std::sync::atomic::Ordering::SeqCst);
    service
        .inner
        .announcer
        .refuses_write_admission("parent is busy");
    service.recover_external_replies().await.unwrap();
    assert_eq!(
        store.claims.load(std::sync::atomic::Ordering::SeqCst),
        claims
    );
    assert!(
        !store
            .get(session.id, action)
            .await
            .unwrap()
            .unwrap()
            .finalized
    );
    assert!(service.inner.announcer.resolved().is_empty());

    service.inner.announcer.recovers();
    service.recover_external_replies().await.unwrap();
    assert!(
        store
            .get(session.id, action)
            .await
            .unwrap()
            .unwrap()
            .finalized
    );
    let replies = service.inner.announcer.resolved();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].message_id, original);
}

#[tokio::test]
async fn an_external_mention_resolves_and_a_followup_can_finish_before_its_announcement() {
    let store = Arc::new(ReplyStore::default());
    let mut service =
        harness_sharing_repo(InMemoryAgentSessionRepo::new()).with_external_replies(store.clone());
    Arc::get_mut(&mut service.inner).unwrap().coding_agents = Box::new(ChosenCodingAgents(false));
    let source = macro_uuid::generate_uuid_v7();
    let mut request = open_external_request("/workspace");
    request.thread = Some(agent_session_core::ports::SessionThread {
        reuse_origin_message: false,
        parent: MessageParent::Channel(Uuid::from_u128(100)),
        thread_id: source,
        message_id: source,
        content: "hello @ehayes".into(),
    });
    let session = service.open_external_session(request).await.unwrap();
    let announced = service.inner.announcer.announced_messages();
    assert_eq!(announced.len(), 1);
    service
        .execute_here(
            session.id,
            HarnessCommand::Turn(TurnSignal::TurnEnded {
                notification_noop: false,
                turn: TurnId(0),
                action_id: Some(AgentActionId::from_uuid(source)),
                stop: StopReason::EndTurn,
                last_text: Some("I am Eric Hayes.".into()),
            }),
        )
        .await
        .unwrap();
    let replies = service.inner.announcer.resolved();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].message_id, announced[0].message_id);
    assert_eq!(
        replies[0].outcome,
        ReplyOutcome::Answered("I am Eric Hayes.".into())
    );

    let followup = macro_uuid::generate_uuid_v7();
    service
        .execute_here(
            session.id,
            HarnessCommand::Turn(TurnSignal::TurnEnded {
                notification_noop: false,
                turn: TurnId(1),
                action_id: Some(AgentActionId::from_uuid(followup)),
                stop: StopReason::EndTurn,
                last_text: Some("I am Eric Hayes, again.".into()),
            }),
        )
        .await
        .unwrap();
    assert_eq!(service.inner.announcer.resolved().len(), 1);
    let prompt = AnnouncePrompt {
        bot_id: session.bot_id,
        origin: AnnounceOrigin {
            reuse_origin_message: false,
            reply_placement: Default::default(),
            parent: MessageParent::Channel(Uuid::from_u128(100)),
            thread_id: source,
            message_id: followup,
        },
        content: "again".into(),
        sender: sender(),
    };
    service
        .announce_external_prompt(session.id, prompt.clone())
        .await
        .unwrap();
    service
        .announce_external_prompt(session.id, prompt)
        .await
        .unwrap();
    assert_eq!(service.inner.announcer.announced_messages().len(), 2);
    let replies = service.inner.announcer.resolved();
    assert_eq!(replies.len(), 2);
    assert_ne!(replies[0].message_id, replies[1].message_id);
    assert_eq!(
        replies[1].outcome,
        ReplyOutcome::Answered("I am Eric Hayes, again.".into())
    );
    assert!(store.pending(100).await.unwrap().is_empty());
}

#[tokio::test]
async fn failed_channel_updates_retry_after_restart_without_reprompting() {
    let repo = InMemoryAgentSessionRepo::new();
    let store = Arc::new(ReplyStore::default());
    let mut service = harness_sharing_repo(repo.clone()).with_external_replies(store.clone());
    Arc::get_mut(&mut service.inner).unwrap().coding_agents = Box::new(ChosenCodingAgents(false));
    let session = service
        .open_external_session(open_external_request("/workspace"))
        .await
        .unwrap();
    let source = macro_uuid::generate_uuid_v7();
    service
        .announce_external_prompt(
            session.id,
            AnnouncePrompt {
                bot_id: session.bot_id,
                origin: AnnounceOrigin {
                    reuse_origin_message: false,
                    reply_placement: Default::default(),
                    parent: MessageParent::Channel(Uuid::from_u128(100)),
                    thread_id: source,
                    message_id: source,
                },
                content: "hello".into(),
                sender: sender(),
            },
        )
        .await
        .unwrap();
    let original = service.inner.announcer.announced_messages()[0].message_id;
    service.inner.announcer.fails("message service unavailable");
    service
        .execute_here(
            session.id,
            HarnessCommand::Turn(TurnSignal::TurnEnded {
                notification_noop: false,
                turn: TurnId(0),
                action_id: Some(AgentActionId::from_uuid(source)),
                stop: StopReason::Cancelled,
                last_text: None,
            }),
        )
        .await
        .unwrap();
    assert_eq!(store.pending(100).await.unwrap().len(), 1);
    let restarted = harness_sharing_repo(repo).with_external_replies(store.clone());
    restarted.recover_external_replies().await.unwrap();
    let replies = restarted.inner.announcer.resolved();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].message_id, original);
    assert_eq!(replies[0].outcome, ReplyOutcome::Cancelled);
    let duplicate = restarted
        .execute_here(
            session.id,
            HarnessCommand::Deliver(DeliverAction::control(ControlEvent {
                action_id: Some(AgentActionId::from_uuid(source)),
                action: AgentAction::prompt("retry"),
                actor: Some(sender()),
                context: None,
                client: None,
                prompter: agent_session_core::model::PrompterKind::User,
            })),
        )
        .await
        .unwrap();
    assert!(matches!(duplicate, CommandOutcome::Completed));
    assert!(restarted.inner.queues.list(session.id).is_empty());
    assert!(store.pending(100).await.unwrap().is_empty());
}

#[tokio::test]
async fn recovery_rebuilds_a_missed_completion_from_the_durable_protocol_log() {
    let repo = InMemoryAgentSessionRepo::new();
    let store = Arc::new(ReplyStore::default());
    let mut service = harness_sharing_repo(repo.clone()).with_external_replies(store.clone());
    Arc::get_mut(&mut service.inner).unwrap().coding_agents = Box::new(ChosenCodingAgents(false));
    let session = service
        .open_external_session(open_external_request("/workspace"))
        .await
        .unwrap();
    let source = macro_uuid::generate_uuid_v7();
    service
        .announce_external_prompt(
            session.id,
            AnnouncePrompt {
                bot_id: session.bot_id,
                origin: AnnounceOrigin {
                    reuse_origin_message: false,
                    reply_placement: Default::default(),
                    parent: MessageParent::Channel(Uuid::from_u128(100)),
                    thread_id: source,
                    message_id: source,
                },
                content: "hello".into(),
                sender: sender(),
            },
        )
        .await
        .unwrap();
    let original = service.inner.announcer.announced_messages()[0].message_id;
    // The actor committed the answer, but the process died before TurnEnded
    // reached the harness. A new harness has only the log and reply journal.
    repo.extend_log(agent_fold_core::testing::parse_log_as(
        session.id,
        &agent_fold_core::testing::TURN.replace("prompt-1", &source.to_string()),
    ));
    store
        .rows
        .lock()
        .unwrap()
        .get_mut(&(session.id, AgentActionId::from_uuid(source)))
        .unwrap()
        .created_at -= chrono::TimeDelta::hours(25);
    let restarted = harness_sharing_repo(repo).with_external_replies(store.clone());
    // A retry can beat the periodic recovery worker; the durable prompt alone
    // must prevent re-executing it.
    let duplicate = restarted
        .execute_here(
            session.id,
            HarnessCommand::Deliver(DeliverAction::control(ControlEvent {
                action_id: Some(AgentActionId::from_uuid(source)),
                action: AgentAction::prompt("retry"),
                actor: Some(sender()),
                context: None,
                client: None,
                prompter: agent_session_core::model::PrompterKind::User,
            })),
        )
        .await
        .unwrap();
    assert!(matches!(duplicate, CommandOutcome::Completed));
    assert!(restarted.inner.queues.list(session.id).is_empty());
    restarted.recover_external_replies().await.unwrap();
    let replies = restarted.inner.announcer.resolved();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].message_id, original);
    assert_eq!(replies[0].outcome, ReplyOutcome::Answered("Done.".into()));
    assert!(store.pending(100).await.unwrap().is_empty());
}

#[tokio::test]
async fn successful_announcements_are_not_repeated_after_restart() {
    let repo = InMemoryAgentSessionRepo::new();
    let store = Arc::new(ReplyStore::default());
    let mut service = harness_sharing_repo(repo.clone()).with_external_replies(store.clone());
    Arc::get_mut(&mut service.inner).unwrap().coding_agents = Box::new(ChosenCodingAgents(false));
    let session = service
        .open_external_session(open_external_request("/workspace"))
        .await
        .unwrap();
    let source = macro_uuid::generate_uuid_v7();
    let action = AgentActionId::from_uuid(source);
    service
        .announce_external_prompt(
            session.id,
            AnnouncePrompt {
                bot_id: session.bot_id,
                origin: AnnounceOrigin {
                    reuse_origin_message: false,
                    reply_placement: Default::default(),
                    parent: MessageParent::Channel(Uuid::from_u128(100)),
                    thread_id: source,
                    message_id: source,
                },
                content: "hello".into(),
                sender: sender(),
            },
        )
        .await
        .unwrap();
    let original = service.inner.announcer.announced_messages()[0].message_id;
    let restarted = harness_sharing_repo(repo).with_external_replies(store.clone());
    restarted.recover_external_replies().await.unwrap();
    assert!(restarted.inner.announcer.announced().is_empty());
    assert!(restarted.inner.announcer.resolved().is_empty());
    store
        .rows
        .lock()
        .unwrap()
        .get_mut(&(session.id, action))
        .unwrap()
        .created_at -= chrono::TimeDelta::hours(25);
    restarted.recover_external_replies().await.unwrap();
    assert_eq!(store.pending(100).await.unwrap().len(), 1);
    assert!(
        store
            .get(session.id, action)
            .await
            .unwrap()
            .unwrap()
            .completion
            .is_none()
    );
    assert!(restarted.inner.announcer.resolved().is_empty());
    restarted
        .inner
        .complete_external_reply(
            session.id,
            action,
            TurnId(0),
            ReplyOutcome::Answered("Late answer".into()),
        )
        .await;
    let replies = restarted.inner.announcer.resolved();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].message_id, original);
    assert_eq!(
        replies[0].outcome,
        ReplyOutcome::Answered("Late answer".into())
    );
    assert!(restarted.inner.announcer.announced().is_empty());
    assert!(store.pending(100).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_unauthorized_destination_never_reserves_or_posts_a_reply() {
    let store = Arc::new(ReplyStore::default());
    let mut service =
        harness_sharing_repo(InMemoryAgentSessionRepo::new()).with_external_replies(store.clone());
    let inner = Arc::get_mut(&mut service.inner).unwrap();
    inner.coding_agents = Box::new(ChosenCodingAgents(false));
    inner.prompt_context = PromptContextMock::unauthorized("access revoked");
    let session = service
        .open_external_session(open_external_request("/workspace"))
        .await
        .unwrap();
    let source = macro_uuid::generate_uuid_v7();
    let result = service
        .announce_external_prompt(
            session.id,
            AnnouncePrompt {
                bot_id: session.bot_id,
                origin: AnnounceOrigin {
                    reuse_origin_message: false,
                    reply_placement: Default::default(),
                    parent: MessageParent::Channel(Uuid::from_u128(100)),
                    thread_id: source,
                    message_id: source,
                },
                content: "hello".into(),
                sender: sender(),
            },
        )
        .await;
    assert!(matches!(result, Err(HarnessError::PromptContext(_))));
    assert!(store.rows.lock().unwrap().is_empty());
    assert!(service.inner.announcer.announced().is_empty());
}

#[tokio::test]
async fn recovery_finishes_a_turn_interrupted_before_an_acp_response() {
    let repo = InMemoryAgentSessionRepo::new();
    let store = Arc::new(ReplyStore::default());
    let mut service = harness_sharing_repo(repo.clone()).with_external_replies(store.clone());
    Arc::get_mut(&mut service.inner).unwrap().coding_agents = Box::new(ChosenCodingAgents(false));
    let session = service
        .open_external_session(open_external_request("/workspace"))
        .await
        .unwrap();
    let source = macro_uuid::generate_uuid_v7();
    service
        .announce_external_prompt(
            session.id,
            AnnouncePrompt {
                bot_id: session.bot_id,
                origin: AnnounceOrigin {
                    reuse_origin_message: false,
                    reply_placement: Default::default(),
                    parent: MessageParent::Channel(Uuid::from_u128(100)),
                    thread_id: source,
                    message_id: source,
                },
                content: "hello".into(),
                sender: sender(),
            },
        )
        .await
        .unwrap();
    let interrupted = agent_fold_core::testing::TURN
        .lines()
        .take(6)
        .collect::<Vec<_>>()
        .join("\n")
        .replace("prompt-1", &source.to_string());
    repo.extend_log(agent_fold_core::testing::parse_log_as(
        session.id,
        &interrupted,
    ));
    store
        .rows
        .lock()
        .unwrap()
        .get_mut(&(session.id, AgentActionId::from_uuid(source)))
        .unwrap()
        .created_at -= chrono::TimeDelta::hours(25);
    service.recover_external_replies().await.unwrap();
    assert!(service.inner.announcer.resolved().is_empty());
    assert_eq!(store.pending(100).await.unwrap().len(), 1);
    service
        .inner
        .sessions
        .mark_disconnected(session.id)
        .await
        .unwrap();
    let restarted = harness_sharing_repo(repo).with_external_replies(store.clone());
    restarted.recover_external_replies().await.unwrap();
    let replies = restarted.inner.announcer.resolved();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].outcome, ReplyOutcome::Failed);
    assert!(store.pending(100).await.unwrap().is_empty());
}
