//! Opening an external session against the Postgres session repository.

use super::*;
use agent_harness_core::external_replies::*;

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn creation_retries_repair_reservation_for_both_primary_key_and_thread_conflicts(
    pool: sqlx::PgPool,
) {
    let macro_user = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'asker@example.com', 'asker@example.com', 'external-reply-test')", macro_user).execute(&pool).await.unwrap();
    sqlx::query!(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|asker@example.com', 'asker@example.com', $1)"#, macro_user).execute(&pool).await.unwrap();
    use bots_core::models::{BotOwner, CreateBotRequest};
    use bots_core::ports::BotRepo;
    let bot = bots_outbound::pg_bots_repo::PgBotsRepo::new(pool.clone())
        .create_owned_bot(
            BotOwner::User {
                user_id: sender().to_string(),
            },
            sender(),
            CreateBotRequest {
                team_id: None,
                name: "External chat agent".into(),
                handle: format!("external-{}", macro_uuid::generate_uuid_v7()),
                description: None,
                avatar_url: None,
                has_agent: None,
            },
        )
        .await
        .unwrap()
        .id;
    let repo = crate::support::postgres_sessions(pool.clone());
    let store = Arc::new(ReplyStore::default());
    let runtimes = RuntimeRegistry::new();
    let service = AgentHarnessService::new(
        None,
        AgentSessionServiceImpl::new(
            repo.clone(),
            FoldedMessageService::new(repo.clone()),
            NoOpRealtime,
            NoOpAgentSessionNameGenerator,
            Arc::new(NoOpTurnObserver),
            Arc::new(RecordingLifecyclePublisher::new()),
            ReplicaId::mint(),
        ),
        MockContainerManager::new(),
        AnnouncerMock::new(),
        TestConnections::new(MirrorBindings::default(), Arc::clone(&runtimes)),
        PromptContextMock::default(),
        PromptComposerMock::default(),
        EgressProvisionerMock::new(),
        NoPeers,
        KindDefaultPolicies,
        ChosenCodingAgents(false),
        HarnessDefaults::new(SessionDefaults {
            bot_id: BotId::TEST_A,
            model: "fixed".into(),
            harness: "macrod".into(),
            repo_url: None,
        }),
        RecordingLifecyclePublisher::new(),
        agent_harness_core::pending::PendingCommands::new(),
        NotifierMock::new(),
    )
    .with_session_funding(admitting_funding())
    .with_external_replies(store.clone());
    let id = AgentSessionId::new();
    let source = macro_uuid::generate_uuid_v7();
    use channels_core::agent_dm::AgentDmRepo;
    let channel = channels_outbound::pg_channels_repo::PgChannelsRepo::new(pool.clone())
        .ensure(sender(), bot)
        .await
        .unwrap()
        .dm
        .channel_id;
    sqlx::query!("INSERT INTO comms_messages (id, sender_id, content, parent_entity_type, parent_entity_id) VALUES ($1, 'macro|asker@example.com', 'hello', 'channel', $2)", source, channel.to_string()).execute(&pool).await.unwrap();
    let mut request = open_external_request("/workspace");
    request.id = Some(id);
    request.bot_id = bot;
    request.thread = Some(agent_session_core::ports::SessionThread {
        reuse_origin_message: false,
        parent: MessageParent::Channel(channel),
        thread_id: source,
        message_id: source,
        content: "hello".into(),
    });
    store
        .fail_reserve
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(
        service
            .open_external_session(request.clone())
            .await
            .is_err()
    );
    assert_eq!(repo.get(id).await.unwrap().id, id);
    assert!(store.rows.lock().unwrap().is_empty());
    assert!(matches!(
        service.open_external_session(request.clone()).await,
        Err(AgentSessionError::ThreadSessionExists)
    ));
    let action = AgentActionId::from_uuid(source);
    let reply_id = store
        .get(id, action)
        .await
        .unwrap()
        .unwrap()
        .target
        .unwrap()
        .message_id;
    request.id = Some(AgentSessionId::new());
    assert!(matches!(
        service.open_external_session(request.clone()).await,
        Err(AgentSessionError::ThreadSessionExists)
    ));
    assert_eq!(
        store
            .get(id, action)
            .await
            .unwrap()
            .unwrap()
            .target
            .unwrap()
            .message_id,
        reply_id
    );
    assert_eq!(service.announcer_for_test().announced_messages().len(), 1);
    // The runtime commits its answer and later reconnects with session/load,
    // but the observer callback never reached this harness.
    for entry in agent_fold_core::testing::parse_log_as(
        id,
        &agent_fold_core::testing::TURN.replace("prompt-1", &source.to_string()),
    ) {
        agent_session_core::ports::AgentSessionLogRepo::create(&repo, entry)
            .await
            .unwrap();
    }
    service
        .sessions_for_test()
        .mark_disconnected(id)
        .await
        .unwrap();
    let reloaded = include_str!("external_replies/load.jsonl");
    let mut boundary = None;
    for entry in agent_fold_core::testing::parse_log_as(id, reloaded) {
        let stored = agent_session_core::ports::AgentSessionLogRepo::create(&repo, entry)
            .await
            .unwrap();
        boundary.get_or_insert(stored.id);
    }
    sqlx::query!(
        "UPDATE agent_session SET history_start_log_id = $2 WHERE id = $1",
        id.as_uuid(),
        boundary
    )
    .execute(&pool)
    .await
    .unwrap();
    let visible = service
        .sessions_for_test()
        .folded_session_log(id)
        .await
        .unwrap();
    assert!(!visible.messages.is_empty());
    assert!(
        visible
            .messages
            .iter()
            .all(|message| message.request_id != Some(action))
    );
    let duplicate = service
        .execute_here(
            id,
            HarnessCommand::Deliver(DeliverAction::control(ControlEvent {
                action_id: Some(action),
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
    service.recover_external_replies().await.unwrap();
    let replies = service.announcer_for_test().resolved();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].message_id, reply_id);
    assert_eq!(replies[0].outcome, ReplyOutcome::Answered("Done.".into()));
    assert!(store.pending(100).await.unwrap().is_empty());

    request.bot_id = BotId::TEST_A;
    request.id = Some(id);
    assert!(
        matches!(service.open_external_session(request).await, Err(AgentSessionError::SessionIdTaken(taken)) if taken == id)
    );
}
