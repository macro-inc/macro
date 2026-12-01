use super::*;
use agent_fold::domain::model::TurnId;
use agent_harness_core::conversations::{
    AgentConversations, AgentConversationsService, ConversationError,
};
use agent_harness_core::model::{
    AgentKind, AgentRuntimeConfig, AnnounceOrigin, MentionOrigin, ReplyPlacement,
};
use agent_session::domain::agent_conversation::{AgentConversation, AgentConversationRepo};
use bots::domain::ports::{AgentDmEligibility, BotError, MockBotRepo};
use channels::domain::agent_dm::AgentDmRepo;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;

struct Eligibility(bool);
impl AgentDmEligibility for Eligibility {
    async fn authorize_agent_dm(
        &self,
        _: MacroUserIdStr<'static>,
        _: bot_id::BotId,
    ) -> std::result::Result<(), BotError> {
        if self.0 {
            Ok(())
        } else {
            Err(BotError::Unauthorized)
        }
    }
}

fn conversation(channel: Uuid) -> AgentConversation {
    AgentConversation {
        channel_id: channel,
        bot_id: bot_id::MACRO_NEW_BOT_ID,
    }
}

fn conversations(
    pool: PgPool,
    store: PgConversationTurnStore,
    eligible: bool,
) -> impl AgentConversations {
    AgentConversationsService::new(
        PgChannelsRepo::new(pool.clone()),
        Eligibility(eligible),
        MockBotRepo::new(),
        agent_harness_core::testing::postgres_sessions(pool),
    )
    .with_turns(Arc::new(store))
}

async fn setup(pool: PgPool) -> (PgConversationTurnStore, AgentSessionId, Uuid, OpenSession) {
    let user = macro_user_id::user_id::MacroUserIdStr::try_from_email("dm@example.com").unwrap();
    let channel = PgChannelsRepo::new(pool.clone())
        .ensure(user.clone(), bot_id::MACRO_NEW_BOT_ID)
        .await
        .unwrap()
        .dm
        .channel_id;
    let session = agent_harness_core::testing::postgres_sessions(pool.clone())
        .current_or_create(conversation(channel))
        .await
        .unwrap();
    let source = macro_uuid::generate_uuid_v7();
    let command = OpenSession {
        bot_id: bot_id::MACRO_NEW_BOT_ID,
        runtime: AgentRuntimeConfig {
            kind: AgentKind::InMemory,
            model: "test".to_owned(),
            harness: "macro-inmem".to_owned(),
            instructions: "Keep decisions".to_owned(),
            mcp_servers: agent_session::domain::model::AgentMcpServers::OwnerConnections,
        },
        origin: agent_harness_core::model::SessionOrigin::Mention(MentionOrigin {
            trigger_origin: trigger_context::TriggerOrigin::Unknown,
            reply_placement: ReplyPlacement::Timeline,
            parent: messages::domain::models::MessageParent::Channel(channel),
            thread_id: source,
            message_id: source,
            sender: user,
            content: "Remember this".to_owned(),
            attachments: vec![],
            context: None,
        }),
    };
    (
        PgConversationTurnStore::new(pool),
        session,
        channel,
        command,
    )
}

fn flight(record: &ConversationTurn) -> InFlightTurn {
    InFlightTurn {
        action_id: record.action_id,
        turn: TurnId(0),
        actor: Some(mention_origin(&record.command).sender.clone()),
        announce: Some(AnnounceOrigin {
            reuse_origin_message: false,
            reply_placement: ReplyPlacement::Timeline,
            parent: mention_origin(&record.command).parent.clone(),
            thread_id: record.source_message_id,
            message_id: record.source_message_id,
        }),
        announcement_message_id: Some(macro_uuid::generate_uuid_v7()),
        dispatched_at: chrono::Utc::now(),
        bot_id: None,
        speaks_as_chip: false,
        presented: Vec::new(),
        held_tool_calls: Vec::new(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn replay_after_reset_retains_the_original_session_payload_and_terminal_deduplication(
    pool: PgPool,
) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let original = store
        .admit(session, channel, command.clone())
        .await
        .unwrap();
    let turn = flight(&original);
    assert!(store.claim(original.action_id, &turn).await.unwrap());
    store
        .finish(
            original.action_id,
            ConversationTurnState::Succeeded,
            ReplyOutcome::Answered("Done".into()),
        )
        .await
        .unwrap();
    let new_session = agent_harness_core::testing::postgres_sessions(pool)
        .start_fresh(conversation(channel))
        .await
        .unwrap();
    let mut edited = command;
    mention_origin_mut(&mut edited).content = "An edited message must not rerun".to_owned();
    let duplicate = store.admit(new_session, channel, edited).await.unwrap();
    assert_eq!(duplicate.session_id, session);
    assert_eq!(mention_origin(&duplicate.command).content, "Remember this");
    assert_eq!(duplicate.state, ConversationTurnState::Succeeded);
    assert!(!store.claim(duplicate.action_id, &turn).await.unwrap());
    assert_eq!(store.pending_replies(10).await.unwrap().len(), 1);
    store
        .finalize_reply(duplicate.action_id, &ReplyOutcome::Answered("Done".into()))
        .await
        .unwrap();
    assert!(store.pending_replies(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_replicas_admit_one_record_and_only_one_claim_can_run(pool: PgPool) {
    let (store, session, channel, command) = setup(pool).await;
    let (a, b) = tokio::join!(
        store.admit(session, channel, command.clone()),
        store.admit(session, channel, command)
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(a.action_id, b.action_id);
    assert_eq!(
        store
            .for_conversation(channel, bot_id::MACRO_NEW_BOT_ID, 100)
            .await
            .unwrap()
            .len(),
        1
    );
    let turn = flight(&a);
    let (a, b) = tokio::join!(
        store.claim(a.action_id, &turn),
        store.claim(b.action_id, &turn)
    );
    assert_ne!(a.unwrap(), b.unwrap());
    assert!(store.pending(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn interrupted_work_holds_its_session_queue_until_an_explicit_decision(pool: PgPool) {
    let (store, session, channel, mut command) = setup(pool.clone()).await;
    let interrupted = store
        .admit(session, channel, command.clone())
        .await
        .unwrap();
    store
        .claim(interrupted.action_id, &flight(&interrupted))
        .await
        .unwrap();
    store
        .finish(
            interrupted.action_id,
            ConversationTurnState::Interrupted,
            ReplyOutcome::Failed,
        )
        .await
        .unwrap();
    mention_origin_mut(&mut command).message_id = macro_uuid::generate_uuid_v7();
    store
        .admit(session, channel, command.clone())
        .await
        .unwrap();
    assert!(store.pending(10).await.unwrap().is_empty());
    let fresh = agent_harness_core::testing::postgres_sessions(pool)
        .start_fresh(conversation(channel))
        .await
        .unwrap();
    mention_origin_mut(&mut command).message_id = macro_uuid::generate_uuid_v7();
    store.admit(fresh, channel, command).await.unwrap();
    let pending = store.pending(10).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].session_id, fresh);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_explicit_retry_waits_for_reply_reconciliation_and_mints_only_one_new_attempt(
    pool: PgPool,
) {
    let (store, session, channel, command) = setup(pool).await;
    let first = store.admit(session, channel, command).await.unwrap();
    store.claim(first.action_id, &flight(&first)).await.unwrap();
    store
        .finish(
            first.action_id,
            ConversationTurnState::Failed,
            ReplyOutcome::Failed,
        )
        .await
        .unwrap();
    assert!(
        !store
            .retry(
                first.source_message_id,
                bot_id::MACRO_NEW_BOT_ID,
                first.action_id
            )
            .await
            .unwrap()
    );
    assert!(store.pending(10).await.unwrap().is_empty());
    let retryable = async || {
        store
            .for_conversation(channel, bot_id::MACRO_NEW_BOT_ID, 100)
            .await
            .unwrap()[0]
            .retryable
    };
    assert!(
        !retryable().await,
        "the status says what retry would answer"
    );
    store
        .finalize_reply(first.action_id, &ReplyOutcome::Failed)
        .await
        .unwrap();
    assert!(retryable().await);
    let (a, b) = tokio::join!(
        store.retry(
            first.source_message_id,
            bot_id::MACRO_NEW_BOT_ID,
            first.action_id
        ),
        store.retry(
            first.source_message_id,
            bot_id::MACRO_NEW_BOT_ID,
            first.action_id
        )
    );
    assert_ne!(a.unwrap(), b.unwrap());
    let next = store
        .get(first.source_message_id, bot_id::MACRO_NEW_BOT_ID)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(next.action_id, first.action_id);
    assert_eq!(next.state, ConversationTurnState::Queued);
    assert_eq!(
        mention_origin(&next.command).content,
        mention_origin(&first.command).content
    );
    assert!(next.in_flight.is_none());
    assert!(store.by_action(first.action_id).await.unwrap().is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reply_claims_release_on_drop_and_stale_finalizers_cannot_hide_a_late_answer(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let other_replica = PgConversationTurnStore::new(pool);
    let record = store.admit(session, channel, command).await.unwrap();
    store
        .claim(record.action_id, &flight(&record))
        .await
        .unwrap();
    let lease = store.claim_reply(record.action_id).await.unwrap().unwrap();
    assert!(
        other_replica
            .claim_reply(record.action_id)
            .await
            .unwrap()
            .is_none()
    );
    drop(lease);
    let lease = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            if let Some(lease) = other_replica.claim_reply(record.action_id).await.unwrap() {
                break lease;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    store
        .finish(
            record.action_id,
            ConversationTurnState::Interrupted,
            ReplyOutcome::Failed,
        )
        .await
        .unwrap();
    store
        .finish(
            record.action_id,
            ConversationTurnState::Succeeded,
            ReplyOutcome::Answered("Completed before disconnect".into()),
        )
        .await
        .unwrap();
    store
        .finalize_reply(record.action_id, &ReplyOutcome::Failed)
        .await
        .unwrap();
    let updated = store
        .get(record.source_message_id, bot_id::MACRO_NEW_BOT_ID)
        .await
        .unwrap()
        .unwrap();
    assert!(!updated.reply_finalized);
    assert_eq!(updated.state, ConversationTurnState::Succeeded);
    drop(lease);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn starting_fresh_requires_owner_and_current_persona_access(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let stranger = MacroUserIdStr::try_from_email("stranger@example.com").unwrap();
    let service = conversations(pool.clone(), store.clone(), true);
    assert!(matches!(
        service
            .start_fresh(stranger, conversation(channel), session)
            .await,
        Err(ConversationError::NotFound)
    ));
    let service = conversations(pool.clone(), store, false);
    assert!(matches!(
        service
            .start_fresh(
                mention_origin(&command).sender.clone(),
                conversation(channel),
                session
            )
            .await,
        Err(ConversationError::NotRetryable)
    ));
    assert_eq!(
        agent_harness_core::testing::postgres_sessions(pool)
            .current(conversation(channel))
            .await
            .unwrap(),
        Some(session)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_running_turn_blocks_reset_and_completed_context_is_retained(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let owner = mention_origin(&command).sender.clone();
    let record = store.admit(session, channel, command).await.unwrap();
    let service = conversations(pool.clone(), store.clone(), true);
    assert!(
        store
            .claim(record.action_id, &flight(&record))
            .await
            .unwrap()
    );
    assert!(matches!(
        service
            .start_fresh(owner.clone(), conversation(channel), session)
            .await,
        Err(ConversationError::ContextBusy)
    ));
    store
        .finish(
            record.action_id,
            ConversationTurnState::Succeeded,
            ReplyOutcome::Answered("Remembered".into()),
        )
        .await
        .unwrap();
    service
        .start_fresh(owner.clone(), conversation(channel), session)
        .await
        .unwrap();
    assert!(matches!(
        service
            .start_fresh(owner, conversation(channel), session)
            .await,
        Err(ConversationError::ContextBusy)
    ));
    let sessions = agent_harness_core::testing::postgres_sessions(pool)
        .sessions(conversation(channel))
        .await
        .unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0].session_id, session);
    assert!(!sessions[0].is_current);
    assert!(sessions[1].is_current);
    assert_eq!(
        store
            .get(record.source_message_id, bot_id::MACRO_NEW_BOT_ID)
            .await
            .unwrap()
            .unwrap()
            .state,
        ConversationTurnState::Succeeded
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_released_context_lease_is_free_at_once(pool: PgPool) {
    let (store, session, _, _) = setup(pool.clone()).await;
    let other = PgConversationTurnStore::new(pool);
    for _ in 0..100 {
        let lease = store.claim_context(session).await.unwrap().unwrap();
        assert!(other.claim_context(session).await.unwrap().is_none());
        lease.release().await;
        other
            .claim_context(session)
            .await
            .unwrap()
            .expect("a released lease is free")
            .release()
            .await;
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refused_reset_leaves_the_context_free(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let owner = mention_origin(&command).sender.clone();
    let record = store.admit(session, channel, command).await.unwrap();
    let service = conversations(pool.clone(), store.clone(), true);
    assert!(
        store
            .claim(record.action_id, &flight(&record))
            .await
            .unwrap()
    );
    for _ in 0..50 {
        assert!(matches!(
            service
                .start_fresh(owner.clone(), conversation(channel), session)
                .await,
            Err(ConversationError::ContextBusy)
        ));
        store
            .claim_context(session)
            .await
            .unwrap()
            .expect("the refused reset released its lease")
            .release()
            .await;
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reset_cancels_undispatched_work_and_serializes_with_claims(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let owner = mention_origin(&command).sender.clone();
    let record = store.admit(session, channel, command).await.unwrap();
    let other = PgConversationTurnStore::new(pool.clone());
    let lease = store.claim_context(session).await.unwrap().unwrap();
    assert!(other.claim_context(session).await.unwrap().is_none());
    let mut claiming = tokio::spawn({
        let other = other.clone();
        let turn = flight(&record);
        async move { other.claim(turn.action_id, &turn).await }
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(30), &mut claiming)
            .await
            .is_err()
    );
    // The reset's cancellation is visible before a blocked claimant can run.
    store.cancel_queued(session).await.unwrap();
    drop(lease);
    assert!(!claiming.await.unwrap().unwrap());
    conversations(pool, other, true)
        .start_fresh(owner, conversation(channel), session)
        .await
        .unwrap();
    assert_eq!(
        store
            .get(record.source_message_id, bot_id::MACRO_NEW_BOT_ID)
            .await
            .unwrap()
            .unwrap()
            .state,
        ConversationTurnState::Stopped
    );
    assert!(store.pending(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn settings_remain_pinned_after_reconnect_and_new_sessions_adopt_edits(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let original = ConversationSettings {
        runtime: command.runtime,
        permissions: agent_harness_core::model::PermissionPolicyConfig::Persona {
            kind: AgentKind::External,
            harness_allows_bypass: Some(true),
            auto_accept_permissions: Some(false),
        },
    };
    store.pin_settings(session, original.clone()).await.unwrap();
    let mut edited = original.clone();
    edited.runtime.instructions = "New instructions".into();
    edited.runtime.model = "new-model".into();
    edited.permissions =
        agent_harness_core::model::PermissionPolicyConfig::Fixed(AgentKind::InMemory);
    let reconnected = PgConversationTurnStore::new(pool.clone());
    assert_eq!(
        reconnected
            .pin_settings(session, edited.clone())
            .await
            .unwrap(),
        original
    );
    let fresh = agent_harness_core::testing::postgres_sessions(pool)
        .start_fresh(conversation(channel))
        .await
        .unwrap();
    assert_eq!(
        reconnected
            .pin_settings(fresh, edited.clone())
            .await
            .unwrap(),
        edited
    );
    assert_eq!(reconnected.settings(session).await.unwrap(), Some(original));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_personas_keep_separate_turns_for_one_message(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let coder = AgentConversation {
        channel_id: channel,
        bot_id: bot_id::MACRO_CODER_BOT_ID,
    };
    let coder_session = agent_harness_core::testing::postgres_sessions(pool)
        .current_or_create(coder)
        .await
        .unwrap();
    let mut to_coder = command.clone();
    to_coder.bot_id = coder.bot_id;
    let first = store.admit(session, channel, command).await.unwrap();
    let second = store.admit(coder_session, channel, to_coder).await.unwrap();
    assert_eq!(first.source_message_id, second.source_message_id);
    assert_ne!(first.action_id, second.action_id);
    assert_eq!(second.session_id, coder_session);
    for bot in [bot_id::MACRO_NEW_BOT_ID, coder.bot_id] {
        let turns = store.for_conversation(channel, bot, 100).await.unwrap();
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].bot_id, bot);
    }
    // Each persona's turn runs in its own session, so neither blocks the other.
    assert!(store.claim(first.action_id, &flight(&first)).await.unwrap());
    assert!(
        store
            .claim(second.action_id, &flight(&second))
            .await
            .unwrap()
    );
}

fn mention_origin(command: &OpenSession) -> &MentionOrigin {
    let agent_harness_core::model::SessionOrigin::Mention(origin) = &command.origin else {
        panic!("expected a mention");
    };
    origin
}

fn mention_origin_mut(command: &mut OpenSession) -> &mut MentionOrigin {
    let agent_harness_core::model::SessionOrigin::Mention(origin) = &mut command.origin else {
        panic!("expected a mention");
    };
    origin
}

/// A store over a pool the size of the harness service's, where every kind
/// of lease has a single connection to spare.
async fn production_sized(pool: &PgPool) -> PgConversationTurnStore {
    let small = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    PgConversationTurnStore::new(small)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_bootstrapping_session_does_not_starve_admission_or_replies(pool: PgPool) {
    let (_, session, channel, command) = setup(pool.clone()).await;
    let store = production_sized(&pool).await;
    let record = store.admit(session, channel, command).await.unwrap();
    store
        .claim(record.action_id, &flight(&record))
        .await
        .unwrap();
    // Another conversation's open holds its delivery lease for seconds.
    let _bootstrap = store
        .claim_delivery(AgentSessionId::new())
        .await
        .unwrap()
        .expect("an idle replica leases a bootstrap");
    assert!(
        store.claim_context(session).await.unwrap().is_some(),
        "admission still gets a context lease"
    );
    assert!(
        store.claim_reply(record.action_id).await.unwrap().is_some(),
        "the turn's end still gets its reply lease"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lease_waits_for_a_busy_slot_instead_of_refusing(pool: PgPool) {
    let (_, session, channel, command) = setup(pool.clone()).await;
    let store = production_sized(&pool).await;
    let record = store.admit(session, channel, command).await.unwrap();
    let held = store
        .claim_reply(record.action_id)
        .await
        .unwrap()
        .expect("an idle replica leases a reply");
    let waiting = tokio::spawn({
        let store = store.clone();
        async move { store.claim_reply(AgentActionId::mint()).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert!(
        !waiting.is_finished(),
        "the only slot is busy, so the lease waits"
    );
    drop(held);
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), waiting)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .is_some(),
        "the lease is granted once the slot frees"
    );
}

/// Admitting a message holds up every broker event behind it, so it never
/// waits for the slot a reply being posted holds.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admission_never_waits_behind_a_reply(pool: PgPool) {
    let (_, session, channel, command) = setup(pool.clone()).await;
    let store = production_sized(&pool).await;
    let record = store.admit(session, channel, command).await.unwrap();
    let _reply = store
        .claim_reply(record.action_id)
        .await
        .unwrap()
        .expect("an idle replica leases a reply");
    assert!(
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            store.claim_context(AgentSessionId::new())
        )
        .await
        .expect("admission does not wait for the reply's slot")
        .unwrap()
        .is_some()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recovery_offers_only_turns_a_claim_could_take(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let running = store
        .admit(session, channel, command.clone())
        .await
        .unwrap();
    let mut waiting = command.clone();
    if let agent_harness_core::model::SessionOrigin::Mention(origin) = &mut waiting.origin {
        origin.message_id = macro_uuid::generate_uuid_v7();
    }
    let waiting = store.admit(session, channel, waiting).await.unwrap();
    assert_eq!(
        pending_sources(&store).await,
        [running.source_message_id],
        "only the oldest queued turn of a session is due"
    );
    assert!(
        store
            .claim(running.action_id, &flight(&running))
            .await
            .unwrap()
    );
    assert!(
        pending_sources(&store).await.is_empty(),
        "a turn waiting behind a running one is the running replica's to dispatch"
    );
    store
        .finish(
            running.action_id,
            ConversationTurnState::Succeeded,
            ReplyOutcome::Answered("Done".to_owned()),
        )
        .await
        .unwrap();
    assert_eq!(pending_sources(&store).await, [waiting.source_message_id]);
}

async fn pending_sources(store: &PgConversationTurnStore) -> Vec<Uuid> {
    store
        .pending(50)
        .await
        .unwrap()
        .into_iter()
        .map(|turn| turn.source_message_id)
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_delivery_attempt_never_fails_a_turn_another_replica_claimed(pool: PgPool) {
    let (store, session, channel, command) = setup(pool.clone()).await;
    let record = store.admit(session, channel, command).await.unwrap();
    let other_replica = PgConversationTurnStore::new(pool);
    assert!(
        other_replica
            .claim(record.action_id, &flight(&record))
            .await
            .unwrap()
    );
    store.fail_queued(record.action_id).await.unwrap();
    let after = store.by_action(record.action_id).await.unwrap().unwrap();
    assert_eq!(after.state, ConversationTurnState::Running);
    assert!(after.outcome.is_none());
}

/// Post another message to `session` and leave its turn `state`.
async fn turn_in(
    store: &PgConversationTurnStore,
    session: AgentSessionId,
    channel: Uuid,
    command: &mut OpenSession,
    state: ConversationTurnState,
) -> ConversationTurn {
    mention_origin_mut(command).message_id = macro_uuid::generate_uuid_v7();
    let record = store
        .admit(session, channel, command.clone())
        .await
        .unwrap();
    match state {
        ConversationTurnState::Queued => {}
        ConversationTurnState::Running => {
            assert!(
                store
                    .claim(record.action_id, &flight(&record))
                    .await
                    .unwrap()
            );
        }
        ConversationTurnState::Succeeded => store
            .finish(
                record.action_id,
                state,
                ReplyOutcome::Answered("Done".into()),
            )
            .await
            .unwrap(),
        state => store
            .finish(record.action_id, state, ReplyOutcome::Failed)
            .await
            .unwrap(),
    }
    record
}

/// What a conversation reports stays bounded as it grows: what still waits or
/// runs, where each session's context starts, and its latest turns.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_conversation_reports_what_it_shows_however_long_it_grows(pool: PgPool) {
    use ConversationTurnState::{Failed, Queued, Running, Succeeded};
    let (store, session, channel, mut command) = setup(pool.clone()).await;
    let first = turn_in(&store, session, channel, &mut command, Succeeded).await;
    let running = turn_in(&store, session, channel, &mut command, Running).await;
    // Older than the latest two, and neither waiting nor where a context starts.
    turn_in(&store, session, channel, &mut command, Failed).await;
    turn_in(&store, session, channel, &mut command, Succeeded).await;
    let fresh = agent_harness_core::testing::postgres_sessions(pool)
        .start_fresh(conversation(channel))
        .await
        .unwrap();
    let fresh_first = turn_in(&store, fresh, channel, &mut command, Succeeded).await;
    let latest_failure = turn_in(&store, fresh, channel, &mut command, Failed).await;
    let latest = turn_in(&store, fresh, channel, &mut command, Queued).await;

    let reported: Vec<Uuid> = store
        .for_conversation(channel, bot_id::MACRO_NEW_BOT_ID, 2)
        .await
        .unwrap()
        .into_iter()
        .map(|turn| turn.source_message_id)
        .collect();
    assert_eq!(
        reported,
        [first, running, fresh_first, latest_failure, latest].map(|turn| turn.source_message_id)
    );
}

/// The conversation reports only its latest turns, but a failure older than
/// them can still be retried.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failure_older_than_the_reported_turns_still_retries(pool: PgPool) {
    use ConversationTurnState::{Failed, Succeeded};
    let (store, session, channel, mut command) = setup(pool.clone()).await;
    let owner = mention_origin(&command).sender.clone();
    turn_in(&store, session, channel, &mut command, Succeeded).await;
    let failed = turn_in(&store, session, channel, &mut command, Failed).await;
    for _ in 0..100 {
        turn_in(&store, session, channel, &mut command, Succeeded).await;
    }
    assert!(
        !store
            .for_conversation(channel, bot_id::MACRO_NEW_BOT_ID, 100)
            .await
            .unwrap()
            .iter()
            .any(|turn| turn.source_message_id == failed.source_message_id)
    );

    conversations(pool, store.clone(), true)
        .retry(
            owner,
            conversation(channel),
            failed.source_message_id,
            failed.action_id,
        )
        .await
        .unwrap();
    assert_eq!(
        store
            .get(failed.source_message_id, bot_id::MACRO_NEW_BOT_ID)
            .await
            .unwrap()
            .unwrap()
            .state,
        ConversationTurnState::Queued
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn terminal_reply_ids_require_the_current_unfinalized_attempt_and_saved_flight(pool: PgPool) {
    let (store, session, channel, command) = setup(pool).await;
    let record = store.admit(session, channel, command).await.unwrap();
    let mut original = flight(&record);
    original.announcement_message_id = None;
    let mut reserved = original.clone();
    reserved.presented.push(macro_uuid::generate_uuid_v7());
    reserved.announcement_message_id = reserved.presented.last().copied();
    assert!(store.claim(record.action_id, &original).await.unwrap());
    assert!(
        !store
            .record_reply_flight(record.action_id, &original, &reserved)
            .await
            .unwrap(),
        "running attempts use progress persistence"
    );
    store
        .finish(
            record.action_id,
            ConversationTurnState::Failed,
            ReplyOutcome::Failed,
        )
        .await
        .unwrap();
    assert!(
        store
            .record_reply_flight(record.action_id, &original, &reserved)
            .await
            .unwrap()
    );
    let mut stale = reserved.clone();
    stale.presented.push(macro_uuid::generate_uuid_v7());
    assert!(
        !store
            .record_reply_flight(record.action_id, &original, &stale)
            .await
            .unwrap(),
        "a stale flight cannot overwrite already reserved IDs"
    );
    assert!(
        !store
            .retry(record.source_message_id, record.bot_id, record.action_id)
            .await
            .unwrap()
    );
    let status = store
        .for_conversation(channel, record.bot_id, 10)
        .await
        .unwrap();
    assert_eq!(status[0].reply_message_id, reserved.announcement_message_id);
    assert!(!status[0].retryable);
    store
        .finalize_reply(record.action_id, &ReplyOutcome::Failed)
        .await
        .unwrap();
    assert!(
        !store
            .record_reply_flight(record.action_id, &reserved, &stale)
            .await
            .unwrap(),
        "finalized replies cannot reserve new IDs"
    );
    assert!(
        store
            .retry(record.source_message_id, record.bot_id, record.action_id)
            .await
            .unwrap()
    );
    assert!(
        !store
            .record_reply_flight(record.action_id, &original, &reserved)
            .await
            .unwrap(),
        "a retried attempt no longer owns the record"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn retry_racing_the_first_terminal_reservation_cannot_discard_a_postable_reply(pool: PgPool) {
    let (store, session, channel, command) = setup(pool).await;
    let record = store.admit(session, channel, command).await.unwrap();
    let mut original = flight(&record);
    original.announcement_message_id = None;
    assert!(store.claim(record.action_id, &original).await.unwrap());
    store
        .finish(
            record.action_id,
            ConversationTurnState::Failed,
            ReplyOutcome::Failed,
        )
        .await
        .unwrap();
    let mut reserved = original.clone();
    reserved.presented.push(macro_uuid::generate_uuid_v7());
    reserved.announcement_message_id = reserved.presented.last().copied();
    let (retry, saved) = tokio::join!(
        store.retry(record.source_message_id, record.bot_id, record.action_id),
        store.record_reply_flight(record.action_id, &original, &reserved),
    );
    assert_ne!(
        retry.unwrap(),
        saved.unwrap(),
        "either retry takes ownership or reservation blocks retry, never both"
    );
}
