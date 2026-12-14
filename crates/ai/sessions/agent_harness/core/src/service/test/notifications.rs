use super::*;
use crate::model::ReplyOutcome;
use agent_fold_core::ports::FoldedMessageRepo as _;
use agent_runtime_protocol_core::notification::{
    ImportPlan, NotificationEvent, input_from_runtime,
};
use agent_session_core::notifications::*;
use macro_uuid::Uuid;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
struct Outbox {
    pending: Mutex<Vec<PendingNotification>>,
    claimed: Mutex<Option<NotificationBatch>>,
    completed: Mutex<Vec<NotificationOutcome>>,
    fail_ack: AtomicBool,
    fail_renew: AtomicBool,
    renewals: Mutex<Vec<Uuid>>,
    expired: AtomicBool,
    session: Mutex<Option<AgentSessionId>>,
    origins: Mutex<std::collections::HashMap<Uuid, crate::owner_wakes::ReviewOrigin>>,
}
impl crate::owner_wakes::ReviewOrigins for Outbox {
    fn review_origin(
        &self,
        _: AgentSessionId,
        review: Uuid,
    ) -> crate::owner_wakes::ReviewOriginFuture<'_> {
        let origin = self.origins.lock().unwrap().get(&review).cloned();
        Box::pin(async move { Ok(origin) })
    }
}
impl NotificationStore for Outbox {
    fn pending_sessions(
        &self,
        after: Option<AgentSessionId>,
    ) -> NotificationFuture<'_, Vec<AgentSessionId>> {
        Box::pin(async move {
            let mut sessions: Vec<_> = if self.expired.load(Ordering::SeqCst) {
                self.session.lock().unwrap().iter().copied().collect()
            } else {
                self.pending
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|row| row.wake)
                    .map(|row| row.session_id)
                    .collect()
            };
            sessions.sort_by_key(AgentSessionId::as_uuid);
            sessions.dedup();
            sessions.retain(|id| after.is_none_or(|cursor| id.as_uuid() > cursor.as_uuid()));
            sessions.truncate(100);
            Ok(sessions)
        })
    }
    fn claim(
        &self,
        session: AgentSessionId,
        real_prompt: bool,
    ) -> NotificationFuture<'_, Option<NotificationBatch>> {
        Box::pin(async move {
            let mut claimed = self.claimed.lock().unwrap();
            if self.expired.swap(false, Ordering::SeqCst)
                && let Some(batch) = claimed.as_mut()
            {
                batch.lease_id = macro_uuid::generate_uuid_v7();
                return Ok(Some(batch.clone()));
            }
            if claimed.is_some() {
                return Ok(None);
            }
            let mut pending = self.pending.lock().unwrap();
            if pending.is_empty() || (!real_prompt && !pending.iter().any(|row| row.wake)) {
                return Ok(None);
            }
            let (selected, waiting): (Vec<_>, Vec<_>) = pending
                .drain(..)
                .partition(|row| row.session_id == session && (real_prompt || row.wake));
            *pending = waiting;
            if selected.is_empty() {
                return Ok(None);
            }
            let batch = NotificationBatch {
                lease_id: macro_uuid::generate_uuid_v7(),
                action_id: AgentActionId::mint(),
                wake: selected.iter().any(|row| row.wake),
                notifications: selected.into_iter().map(|row| row.notification).collect(),
                producer_contexts: vec![],
            };
            *claimed = Some(batch.clone());
            Ok(Some(batch))
        })
    }
    fn bind_action(&self, _: Uuid, action: AgentActionId) -> NotificationFuture<'_, ()> {
        Box::pin(async move {
            if let Some(batch) = self.claimed.lock().unwrap().as_mut() {
                batch.action_id = action;
            }
            Ok(())
        })
    }
    fn defer_until_prompt(&self, _: Uuid) -> NotificationFuture<'_, ()> {
        Box::pin(async {
            if let Some(batch) = self.claimed.lock().unwrap().take() {
                let session_id = self.session.lock().unwrap().unwrap();
                self.pending
                    .lock()
                    .unwrap()
                    .extend(batch.notifications.into_iter().map(|notification| {
                        PendingNotification {
                            session_id,
                            notification,
                            dedupe_key: String::new(),
                            wake: false,
                            producer_context: Default::default(),
                        }
                    }));
            }
            Ok(())
        })
    }
    fn renew(&self, lease: Uuid) -> NotificationFuture<'_, ()> {
        Box::pin(async move {
            self.renewals.lock().unwrap().push(lease);
            if self.fail_renew.load(Ordering::SeqCst) {
                return Err(rootcause::report!("renew unavailable").into());
            }
            Ok(())
        })
    }
    fn complete(&self, lease: Uuid, outcome: NotificationOutcome) -> NotificationFuture<'_, ()> {
        Box::pin(async move {
            if self.fail_ack.load(Ordering::SeqCst) {
                return Err(rootcause::report!("ack unavailable").into());
            }
            let mut claimed = self.claimed.lock().unwrap();
            if claimed
                .as_ref()
                .is_some_and(|batch| batch.lease_id == lease)
            {
                claimed.take();
                self.completed.lock().unwrap().push(outcome);
            }
            Ok(())
        })
    }
    fn release(&self, _: Uuid) -> NotificationFuture<'_, ()> {
        Box::pin(async {
            self.expired.store(true, Ordering::SeqCst);
            Ok(())
        })
    }
    fn enqueue(&self, notification: PendingNotification) -> NotificationFuture<'_, ()> {
        Box::pin(async move {
            *self.session.lock().unwrap() = Some(notification.session_id);
            self.pending.lock().unwrap().push(notification);
            Ok(())
        })
    }
}

fn harness_with_outbox(outbox: Arc<Outbox>) -> (TestBench, TurnSignals) {
    harness_with_journal_and_policy(
        PromptContextMock::default(),
        PromptComposerMock::default(),
        KindDefaultPolicies,
        HarnessDefaultCodingAgents,
        EgressProvisionerMock::new(),
        None,
        None,
        Some(outbox.clone()),
        None,
        Some(outbox),
    )
}
async fn event(outbox: &Outbox, session: AgentSessionId, review: Uuid, wake: bool) {
    outbox
        .enqueue(
            PendingNotification::new(ProduceNotification {
                session_id: session,
                // An `import.planned`: it acts for nobody unless `review`
                // is one a turn acting for the owner presented (see
                // `presented_review`).
                event: NotificationEvent::ImportPlanned {
                    review,
                    plan: ImportPlan {
                        source: Default::default(),
                        copy: 1,
                        task_lists: 0,
                        skipped: 0,
                        by_hand: 0,
                    },
                },
                dedupe_key: None,
                wake,
            })
            .unwrap(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn discovery_moves_past_a_full_page_of_unreachable_sessions() {
    let outbox = Arc::new(Outbox::default());
    let ((service, _, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    for value in 1..=100 {
        event(
            &outbox,
            AgentSessionId::new_from_uuid(Uuid::from_u128(value)),
            Uuid::now_v7(),
            true,
        )
        .await;
    }
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    assert_eq!(prompts(&container.agent()).len(), 1);
    assert_eq!(outbox.pending.lock().unwrap().len(), 101);
    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(4).await;
    assert_eq!(prompts(&container.agent()).len(), 2);
    assert_eq!(outbox.pending.lock().unwrap().len(), 100);
    container.agent().completes_prompt().await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    assert_eq!(prompts(&container.agent()).len(), 2);
    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(5).await;
    assert_eq!(prompts(&container.agent()).len(), 3);
}

#[tokio::test]
async fn events_behind_busy_turn_coalesce_with_system_authority_and_no_user_message() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let open = service.execute(id, HarnessCommand::Open(open_command()));
    let drive = async {
        containers.first_spawned().await;
        let container = containers.container(id).unwrap();
        complete_session_handshake(&container).await;
        container.agent().wait_for_requests(3).await;
        container
    };
    let (opened, container) = tokio::join!(open, drive);
    opened.unwrap();
    event(&outbox, id, Uuid::now_v7(), true).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    assert_eq!(
        prompts(&container.agent()).len(),
        1,
        "busy sessions do not accept overlapping invocations"
    );
    container.agent().completes_prompt().await;
    turns.settled(id).await;
    container.agent().wait_for_requests(4).await;
    assert_eq!(prompts(&container.agent()).len(), 2);
    let prompter = repo.turn_prompter(id).await.unwrap().unwrap();
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
    let requests = container.agent().received_frames();
    let input = requests
        .iter()
        .find_map(|frame| input_from_runtime(&ToRuntimeMessage::Acp(AcpMessage(frame.clone()))))
        .unwrap();
    assert_eq!(input.notifications.len(), 2);
    let messages = FoldedMessageService::new(repo.clone())
        .messages(id)
        .await
        .unwrap();
    assert_eq!(
        messages
            .iter()
            .filter(|message| matches!(message.author, agent_fold_core::model::Author::User { .. }))
            .count(),
        1
    );
}

#[tokio::test]
async fn quiet_event_waits_for_user_prompt_and_keeps_the_user_as_prompter() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), false).await;
    service.recover_notifications().await.unwrap();
    assert_eq!(prompts(&container.agent()).len(), 1);
    let command = forward_message("continue my request");
    let actor = command.actor.clone();
    service
        .execute(id, HarnessCommand::Deliver(command))
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    let prompter = repo.turn_prompter(id).await.unwrap().unwrap();
    assert_eq!(prompter.kind, agent_session_core::model::PrompterKind::User);
    assert_eq!(prompter.user, actor);
    let input = container
        .agent()
        .received_frames()
        .iter()
        .find_map(|frame| input_from_runtime(&ToRuntimeMessage::Acp(AcpMessage(frame.clone()))))
        .unwrap();
    assert!(!input.system_turn);
    assert_eq!(input.notifications.len(), 1);
}

#[tokio::test]
async fn failed_acknowledgment_retries_without_starting_another_turn() {
    let outbox = Arc::new(Outbox::default());
    let ((service, _, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(4).await;
    outbox.fail_ack.store(true, Ordering::SeqCst);
    container.agent().completes_prompt().await;
    turns.settled(id).await;
    // This command is serialized after the end signal, so no polling is needed.
    service
        .execute(id, HarnessCommand::DrainNotifications)
        .await
        .unwrap_err();
    assert_eq!(prompts(&container.agent()).len(), 2);
    outbox.fail_ack.store(false, Ordering::SeqCst);
    service.recover_notifications().await.unwrap();
    assert_eq!(
        outbox.completed.lock().unwrap().as_slice(),
        &[NotificationOutcome::Delivered]
    );
    assert_eq!(prompts(&container.agent()).len(), 2);
}

#[tokio::test]
async fn recovery_waits_for_running_delivery_without_reprompting() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(4).await;
    service.inner.notification_batches.remove(&id);
    service.inner.busy.clear(id);
    outbox.expired.store(true, Ordering::SeqCst);
    service.recover_notifications().await.unwrap();
    assert_eq!(prompts(&container.agent()).len(), 2);
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().kind,
        agent_session_core::model::PrompterKind::System
    );
    container.agent().completes_prompt().await;
    turns.settled(id).await;
    service
        .execute(id, HarnessCommand::DrainNotifications)
        .await
        .unwrap();
    assert_eq!(
        outbox.completed.lock().unwrap().as_slice(),
        &[NotificationOutcome::Delivered]
    );
}

#[tokio::test]
async fn recovered_system_identity_overrides_a_legacy_wire_owner() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    let command = forward_message("legacy review outcome");
    let action = command.id;
    assert!(command.actor.is_some());
    service
        .execute(id, HarnessCommand::Deliver(command))
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    let batch = outbox.claim(id, false).await.unwrap().unwrap();
    outbox.bind_action(batch.lease_id, action).await.unwrap();
    // PostgreSQL's legacy claim already conditionally demoted this action.
    repo.set_turn_prompter(
        id,
        &agent_session_core::model::TurnPrompter {
            kind: agent_session_core::model::PrompterKind::System,
            action_id: action,
            user: None,
            client: None,
        },
    )
    .await
    .unwrap();
    service.inner.busy.clear(id);
    outbox.expired.store(true, Ordering::SeqCst);
    service.recover_notifications().await.unwrap();
    let recovered = service.inner.busy.turn(id).unwrap();
    assert_eq!(recovered.action_id, action);
    assert!(recovered.actor.is_none());
    assert_eq!(prompts(&container.agent()).len(), 2);
}

#[tokio::test]
async fn quiet_batch_recovery_keeps_its_real_prompt_identity() {
    for opaque in [false, true] {
        let outbox = Arc::new(Outbox::default());
        let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
        let id = AgentSessionId::new();
        let container = live_session(&service, &containers, id).await;
        turns.settled(id).await;
        event(&outbox, id, Uuid::now_v7(), false).await;
        let command = forward_message("owner request");
        let original_id = command.id;
        let original_actor = command.actor.clone();
        service
            .execute(id, HarnessCommand::Deliver(command))
            .await
            .unwrap();
        container.agent().wait_for_requests(4).await;
        assert_eq!(
            outbox.claimed.lock().unwrap().as_ref().unwrap().action_id,
            original_id
        );
        service.inner.notification_batches.remove(&id);
        if opaque {
            outbox
                .claimed
                .lock()
                .unwrap()
                .as_mut()
                .unwrap()
                .notifications
                .clear();
        }
        service.inner.busy.clear(id);
        outbox.expired.store(true, Ordering::SeqCst);
        service
            .execute(id, HarnessCommand::Deliver(forward_message("next request")))
            .await
            .unwrap();
        assert_eq!(prompts(&container.agent()).len(), 2);
        let prompter = repo.turn_prompter(id).await.unwrap().unwrap();
        assert_eq!(prompter.action_id, original_id);
        assert_eq!(prompter.user, original_actor);
        assert_eq!(service.inner.busy.turn(id).unwrap().actor, original_actor);
        assert_eq!(prompter.kind, agent_session_core::model::PrompterKind::User);
        container.agent().completes_prompt().await;
        turns.settled(id).await;
        container.agent().wait_for_requests(5).await;
        assert_eq!(prompts(&container.agent()).len(), 3);
    }
}

#[tokio::test]
async fn silent_delivery_acknowledges_without_assistant_message_or_settled_notifications() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(4).await;
    let message_count = FoldedMessageService::new(repo.clone())
        .messages(id)
        .await
        .unwrap()
        .len();
    let lifecycle_count = turns.lifecycle().len();
    let push_count = turns.notifier.notified().len();
    container.agent().sends_raw(agent_client_protocol::RawJsonRpcMessage::notification("session/update".into(), serde_json::json!({
        "sessionId":"acp-test", "update":{"sessionUpdate":"agent_message_chunk", "content":{"type":"text","text":"<noop/>"}}
    })).unwrap());
    container.agent().completes_prompt().await;
    turns.settled(id).await;
    service
        .execute(id, HarnessCommand::DrainNotifications)
        .await
        .unwrap();
    assert_eq!(
        outbox.completed.lock().unwrap().as_slice(),
        &[NotificationOutcome::Noop]
    );
    assert_eq!(
        FoldedMessageService::new(repo)
            .messages(id)
            .await
            .unwrap()
            .len(),
        message_count
    );
    assert_eq!(turns.lifecycle().len(), lifecycle_count);
    assert_eq!(turns.notifier.notified().len(), push_count);
}

#[tokio::test]
async fn background_recovery_reconciles_a_quiet_user_turn_before_new_waking_events() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), false).await;
    let command = forward_message("owner request");
    let original = command.id;
    service
        .execute(id, HarnessCommand::Deliver(command))
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    service.inner.notification_batches.remove(&id);
    service.inner.busy.clear(id);
    outbox.expired.store(true, Ordering::SeqCst);
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    assert_eq!(prompts(&container.agent()).len(), 2);
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().action_id,
        original
    );
    assert!(service.inner.busy.turn(id).is_some());
    container.agent().completes_prompt().await;
    turns.settled(id).await;
    container.agent().wait_for_requests(5).await;
    assert_eq!(prompts(&container.agent()).len(), 3);
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().kind,
        agent_session_core::model::PrompterKind::System
    );
}

#[tokio::test]
async fn an_unaccepted_quiet_attempt_defers_without_waking_until_a_real_prompt() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), false).await;
    let original = outbox.claim(id, true).await.unwrap().unwrap();
    outbox.expired.store(true, Ordering::SeqCst);
    service.recover_notifications().await.unwrap();
    assert_eq!(prompts(&container.agent()).len(), 1);
    assert!(outbox.claimed.lock().unwrap().is_none());
    service
        .execute(
            id,
            HarnessCommand::Deliver(forward_message("owner request")),
        )
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    let input = container
        .agent()
        .received_frames()
        .iter()
        .find_map(|frame| input_from_runtime(&ToRuntimeMessage::Acp(AcpMessage(frame.clone()))))
        .unwrap();
    assert_eq!(input.notifications[0].id, original.notifications[0].id);
    assert!(!input.system_turn);
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().kind,
        agent_session_core::model::PrompterKind::User
    );
}

#[tokio::test]
async fn active_leases_reconcile_lost_completion_callbacks_and_late_noop_stays_silent() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(4).await;
    let action = service
        .inner
        .notification_batches
        .get(&id)
        .unwrap()
        .action_id;
    let turn = service.inner.busy.turn(id).unwrap().turn;
    let lifecycle_count = turns.lifecycle().len();
    let push_count = turns.notifier.notified().len();
    // Persist the terminal evidence without calling the observer, as when a
    // replica commits the response just before another replica takes over.
    repo.extend_log(agent_fold_core::testing::parse_log_as(id, &format!(r#"
{{"direction":"to_server","content":{{"type":"acp","jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"acp-test","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"<noop/>"}}}}}}}}}}
{{"direction":"to_server","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","result":{{"stopReason":"end_turn"}}}}}}
"#)));
    service.recover_notifications().await.unwrap();
    assert_eq!(
        outbox.completed.lock().unwrap().as_slice(),
        &[NotificationOutcome::Noop]
    );
    assert!(service.inner.busy.turn(id).is_none());
    assert_eq!(prompts(&container.agent()).len(), 2);
    service
        .execute(
            id,
            HarnessCommand::Turn(TurnSignal::TurnEnded {
                turn,
                action_id: Some(action),
                stop: agent_fold_core::model::StopReason::EndTurn,
                last_text: None,
                notification_noop: true,
            }),
        )
        .await
        .unwrap();
    assert_eq!(turns.lifecycle().len(), lifecycle_count);
    assert_eq!(turns.notifier.notified().len(), push_count);
}

#[tokio::test]
async fn recovering_a_real_prompt_completion_resolves_its_reply_and_deduplicates_the_observer() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, announcer, _), mut turns) =
        harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), false).await;
    service
        .execute(
            id,
            HarnessCommand::Deliver(forward_message("owner request")),
        )
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    let action = service
        .inner
        .notification_batches
        .get(&id)
        .unwrap()
        .action_id;
    let turn = service.inner.busy.turn(id).unwrap().turn;
    let lifecycle_count = turns.lifecycle().len();
    let reply_count = announcer.resolved().len();
    repo.extend_log(agent_fold_core::testing::parse_log_as(id, &format!(r#"
{{"direction":"to_server","content":{{"type":"acp","jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"acp-test","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"All done."}}}}}}}}}}
{{"direction":"to_server","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","result":{{"stopReason":"end_turn"}}}}}}
"#)));
    service.recover_notifications().await.unwrap();
    assert_eq!(announcer.resolved().len(), reply_count + 1);
    assert_eq!(turns.lifecycle().len(), lifecycle_count + 2);
    let lifecycle_count = turns.lifecycle().len();
    service
        .execute(
            id,
            HarnessCommand::Turn(TurnSignal::TurnEnded {
                turn,
                action_id: Some(action),
                stop: agent_fold_core::model::StopReason::EndTurn,
                last_text: Some("All done.".into()),
                notification_noop: false,
            }),
        )
        .await
        .unwrap();
    assert_eq!(announcer.resolved().len(), reply_count + 1);
    assert_eq!(turns.lifecycle().len(), lifecycle_count);
    assert_eq!(
        outbox.completed.lock().unwrap().as_slice(),
        &[NotificationOutcome::Delivered]
    );
}

#[tokio::test]
async fn recovering_an_interrupted_real_prompt_cleans_up_its_pending_reply() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, announcer, _), mut turns) =
        harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), false).await;
    service
        .execute(
            id,
            HarnessCommand::Deliver(forward_message("owner request")),
        )
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    let reply_count = announcer.resolved().len();
    repo.extend_log(agent_fold_core::testing::parse_log_as(
        id,
        r#"{"direction":"to_server","content":{"type":"event","event":"disconnected"}}"#,
    ));
    service.recover_notifications().await.unwrap();
    assert_eq!(announcer.resolved().len(), reply_count + 1);
    assert!(matches!(
        announcer.resolved().last().unwrap().outcome,
        ReplyOutcome::Failed
    ));
    assert!(service.inner.busy.turn(id).is_none());
    assert!(outbox.claimed.lock().unwrap().is_none());
    assert_eq!(prompts(&container.agent()).len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_blocked_worker_does_not_block_discovery_or_renewal_or_queue_duplicate_drains() {
    let outbox = Arc::new(Outbox::default());
    let ((service, _, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let blocked = AgentSessionId::new_from_uuid(Uuid::from_u128(1));
    let blocked_open = service.enqueue(blocked, HarnessCommand::Open(open_command()), true);
    containers.first_spawned().await;
    let id = AgentSessionId::new();
    let opened = service.enqueue(id, HarnessCommand::Open(open_command()), true);
    let container = containers.wait_for_spawn(id).await;
    complete_handshake(&container).await;
    opened.await.unwrap();
    turns.settled(id).await;
    event(&outbox, blocked, Uuid::now_v7(), true).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();
    assert_eq!(prompts(&container.agent()).len(), 2);
    let pending = service.inner.notification_drains.lock().await[&blocked].clone();
    outbox.fail_renew.store(true, Ordering::SeqCst);
    service.recover_notifications().await.unwrap();
    assert_eq!(outbox.renewals.lock().unwrap().len(), 1);
    assert!(pending.ptr_eq(&service.inner.notification_drains.lock().await[&blocked]));
    // Finish the blocked command using its real transport handshake.
    complete_handshake(&containers.container(blocked).unwrap()).await;
    blocked_open.await.unwrap();
}

#[tokio::test]
async fn a_settled_import_wakes_an_idle_session_with_its_final_report() {
    use agent_runtime_protocol_core::notification::{
        ImportOutcome, ImportSettlement, ImportWorkspace, ReviewSettlement,
    };
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;
    let review = Uuid::now_v7();
    outbox
        .enqueue(
            PendingNotification::new(ProduceNotification {
                session_id: id,
                event: NotificationEvent::ReviewSettled {
                    review,
                    settlement: ReviewSettlement::Import {
                        import: ImportSettlement {
                            warnings: Vec::new(),
                            source: ImportWorkspace::Notion,
                            outcome: ImportOutcome::Completed,
                            error: None,
                            error_kind: None,
                            imported: 3,
                            planned: 3,
                            documents: 3,
                            databases: 0,
                            database_rows: 0,
                            partial_database_rows: 0,
                            task_lists: 0,
                            task_rows: 0,
                            skipped: 1,
                            not_written: 0,
                            shared_with_team: 0,
                            already_in_macro: 0,
                            waiting_on_teammates: 0,
                            root_folder_id: None,
                            failures: Vec::new(),
                            failure_count: None,
                            details_truncated: false,
                            hand_items: Vec::new(),
                        },
                    },
                },
                dedupe_key: None,
                wake: true,
            })
            .unwrap(),
        )
        .await
        .unwrap();

    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(4).await;

    let prompt = prompts(&container.agent());
    let ContentBlock::Text(context) = &prompt.last().unwrap()[0] else {
        panic!("the events lead the prompt");
    };
    assert!(
        context.text.contains(&format!(
            "<m-notification kind=\"review.settled\" subject=\"{review}\""
        )),
        "{}",
        context.text
    );
    assert!(
        context
            .text
            .contains("&quot;outcome&quot;:&quot;completed&quot;"),
        "{}",
        context.text
    );
    let prompter = repo.turn_prompter(id).await.unwrap().unwrap();
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
}

/// A live session whose owner's first turn ends with the agent's `reply`.
async fn owner_session_answered(
    service: &TestHarness,
    containers: &MockContainerManager,
    id: AgentSessionId,
    reply: &str,
) -> ContainerMock {
    // An in-process chat: a wake's prompter does not depend on the runtime,
    // and a chat opens for its non-staff owner.
    let open = service.execute(id, HarnessCommand::Open(chat_open_command()));
    let drive = async {
        containers.first_spawned().await;
        let container = containers.container(id).unwrap();
        complete_session_handshake(&container).await;
        container.agent().wait_for_requests(3).await;
        answers(&container, reply).await;
        container
    };
    let (opened, container) = tokio::join!(open, drive);
    opened.unwrap();
    container
}

/// The agent ends the running turn with `reply`.
async fn answers(container: &ContainerMock, reply: &str) {
    container.agent().sends_raw(
        agent_client_protocol::RawJsonRpcMessage::notification(
            "session/update".to_owned(),
            serde_json::json!({
                "sessionId": "acp-test",
                "update": {
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": reply}
                }
            }),
        )
        .unwrap(),
    );
    container.agent().completes_prompt().await;
}

/// `actor` prompts the live session from the session itself, and the agent
/// answers `reply`; the session has then been prompted `requests` times.
async fn prompted_and_answered(
    service: &TestHarness,
    container: &ContainerMock,
    turns: &mut TurnSignals,
    id: AgentSessionId,
    actor: DeliverAction,
    requests: usize,
    reply: &str,
) {
    service
        .execute(id, HarnessCommand::Deliver(actor))
        .await
        .unwrap();
    container.agent().wait_for_requests(requests).await;
    answers(container, reply).await;
    turns.settled(id).await;
}

/// The owner's own follow-up prompt, typed into the session.
fn owners_prompt(content: &str) -> DeliverAction {
    DeliverAction::prompt(AgentAction::prompt(content), Some(sender()), None)
}

const ASKS_FOR_CONFLUENCE: &str = "Confluence isn't connected yet. Connect it below.\n\n<m-connect-app>{\"appSlug\":\"confluence\",\"name\":\"Confluence\"}</m-connect-app>";

/// The owner connecting an app wakes the session with an `app.connected`.
async fn app_connected(outbox: &Outbox, session: AgentSessionId) {
    outbox
        .enqueue(
            PendingNotification::new(ProduceNotification {
                session_id: session,
                event: NotificationEvent::AppConnected {
                    app_slug: "confluence".into(),
                    app: "Confluence".into(),
                },
                dedupe_key: None,
                wake: true,
            })
            .unwrap(),
        )
        .await
        .unwrap();
}

/// The prompter of the turn a woken session runs once it has been prompted
/// `requests` times in all.
async fn woken_prompter(
    service: &TestHarness,
    repo: &InMemoryAgentSessionRepo,
    container: &ContainerMock,
    id: AgentSessionId,
    requests: usize,
) -> agent_session_core::model::TurnPrompter {
    service.recover_notifications().await.unwrap();
    container.agent().wait_for_requests(requests).await;
    let input = container
        .agent()
        .received_frames()
        .iter()
        .filter_map(|frame| input_from_runtime(&ToRuntimeMessage::Acp(AcpMessage(frame.clone()))))
        .next_back()
        .unwrap();
    assert!(input.system_turn, "the wake has no human prompt");
    repo.turn_prompter(id).await.unwrap().unwrap()
}

/// Continuing after connecting from the agent's connect card: the turn that
/// asked was the owner's, so the continuation spends the owner's access as
/// a program would, and the owner's own calls are not held as a bot's.
#[tokio::test]
async fn an_app_connected_after_the_owners_turn_acts_for_the_owner() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    let owner = sender();
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().acting_user(),
        Some(&owner),
        "the owner prompted the turn that asked for the app"
    );
    app_connected(&outbox, id).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 4).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::Program,
        "the owner's access, never the owner's word"
    );
    assert_eq!(prompter.acting_user(), Some(&owner));
    assert_eq!(service.inner.busy.turn(id).unwrap().actor, Some(owner));
}

/// The continuation interrupted mid-turn (the runtime disconnected while
/// one of its calls waited) is sent again as the same turn, and keeps the
/// owner's access instead of falling back to acting for nobody.
#[tokio::test]
async fn an_interrupted_continuation_resent_still_acts_for_the_owner() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    app_connected(&outbox, id).await;
    let first = woken_prompter(&service, &repo, &container, id, 4).await;
    assert_eq!(first.kind, agent_session_core::model::PrompterKind::Program);
    repo.extend_log(agent_fold_core::testing::parse_log_as(
        id,
        r#"{"direction":"to_server","content":{"type":"event","event":"disconnected"}}"#,
    ));
    service.inner.notification_batches.remove(&id);
    service.inner.busy.clear(id);
    outbox.expired.store(true, Ordering::SeqCst);
    let resent = woken_prompter(&service, &repo, &container, id, 5).await;
    assert_eq!(
        resent.action_id, first.action_id,
        "the same turn, sent again"
    );
    assert_eq!(
        resent.kind,
        agent_session_core::model::PrompterKind::Program
    );
    assert_eq!(resent.acting_user(), Some(&sender()));
    assert_eq!(service.inner.busy.turn(id).unwrap().actor, Some(sender()));
}

/// Connecting an app is not the owner's word on what somebody else asked
/// for: continuing another person's turn acts for nobody, so its calls on
/// the owner's access still wait for the owner.
#[tokio::test]
async fn an_app_connected_after_someone_elses_turn_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    service
        .execute(
            id,
            HarnessCommand::Deliver(forward_message("list my spaces")),
        )
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    container.agent().completes_prompt().await;
    turns.settled(id).await;
    assert_ne!(
        repo.turn_prompter(id).await.unwrap().unwrap().acting_user(),
        Some(&sender())
    );
    app_connected(&outbox, id).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 5).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
}

/// A wake that carries any other event beside the connection acts for
/// nobody: only the connection is the owner's own report.
#[tokio::test]
async fn an_app_connected_batched_with_another_event_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    app_connected(&outbox, id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 4).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
}

/// The owner asked something else before connecting from the card an
/// earlier turn of theirs offered: the continuation still acts for them, so
/// their own calls are not held for their approval.
#[tokio::test]
async fn an_app_connected_after_the_owner_asked_again_acts_for_the_owner() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        owners_prompt("and the other page?"),
        4,
        "That page has no owner yet.",
    )
    .await;
    app_connected(&outbox, id).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 5).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::Program
    );
    assert_eq!(prompter.acting_user(), Some(&sender()));
}

/// A card from the owner's turn with somebody else's turn after it: the
/// work it continues may be theirs, so the continuation acts for nobody,
/// even though the owner prompted last.
#[tokio::test]
async fn an_app_connected_from_a_card_before_someone_elses_turn_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        forward_message("list my spaces"),
        4,
        "Here are the spaces.",
    )
    .await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        owners_prompt("thanks"),
        5,
        "Glad to help.",
    )
    .await;
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().acting_user(),
        Some(&sender()),
        "the owner prompted last"
    );
    app_connected(&outbox, id).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 6).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
}

/// Somebody else's turn offered the card and the owner prompted after it:
/// connecting continues what that person asked, so it acts for nobody,
/// even though the owner prompted last.
#[tokio::test]
async fn an_app_connected_from_someone_elses_card_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, "Here are your tasks.").await;
    turns.settled(id).await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        forward_message("connect confluence for me"),
        4,
        ASKS_FOR_CONFLUENCE,
    )
    .await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        owners_prompt("thanks"),
        5,
        "Glad to help.",
    )
    .await;
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().acting_user(),
        Some(&sender()),
        "the owner prompted last"
    );
    app_connected(&outbox, id).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 6).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
}

/// A system turn between the owner's card and their latest turn: nobody
/// typed it, so the card no longer continues only the owner's own work and
/// the continuation acts for nobody.
#[tokio::test]
async fn an_app_connected_from_a_card_before_a_system_turn_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    let woken = woken_prompter(&service, &repo, &container, id, 4).await;
    assert_eq!(woken.kind, agent_session_core::model::PrompterKind::System);
    answers(&container, "The import is planned.").await;
    turns.settled(id).await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        owners_prompt("and now?"),
        5,
        "Nothing else yet.",
    )
    .await;
    app_connected(&outbox, id).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 6).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
}

/// No turn of the owner's offered the connected app's button: the turn that
/// asked for it, if any, is not theirs, so the continuation acts for nobody.
#[tokio::test]
async fn an_app_connected_the_owners_latest_turn_did_not_ask_for_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, "Here are your tasks.").await;
    turns.settled(id).await;
    assert_eq!(
        repo.turn_prompter(id).await.unwrap().unwrap().acting_user(),
        Some(&sender())
    );
    app_connected(&outbox, id).await;
    let prompter = woken_prompter(&service, &repo, &container, id, 4).await;
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
}

/// `by` decided `review` from its card: the review is decided, and its
/// approved action is done, both waking the session in one system turn.
async fn review_decided(
    outbox: &Outbox,
    session: AgentSessionId,
    review: Uuid,
    by: &MacroUserIdStr<'static>,
) {
    use agent_runtime_protocol_core::notification::{
        DecisionOutcome, DecisionVia, ReviewOutcome, ReviewSettlement,
    };
    let outcome = ReviewOutcome {
        outcome: DecisionOutcome::Approved,
        by: by.to_string(),
        via: DecisionVia::Card,
        items: Vec::new(),
    };
    for event in [
        NotificationEvent::ReviewDecided {
            review,
            outcome: outcome.clone(),
        },
        NotificationEvent::ReviewSettled {
            review,
            settlement: ReviewSettlement::Actions(outcome),
        },
    ] {
        outbox
            .enqueue(
                PendingNotification::new(ProduceNotification {
                    session_id: session,
                    event,
                    dedupe_key: None,
                    wake: true,
                })
                .unwrap(),
            )
            .await
            .unwrap();
    }
}

/// The session's latest turn presented `review`, for the owner's account.
async fn presented_review(
    outbox: &Outbox,
    repo: &InMemoryAgentSessionRepo,
    id: AgentSessionId,
) -> Uuid {
    let review = Uuid::now_v7();
    let turn = repo.turn_prompter(id).await.unwrap().unwrap().action_id;
    outbox.origins.lock().unwrap().insert(
        review,
        crate::owner_wakes::ReviewOrigin {
            raised_in: Some(turn),
            decided_by: None,
            acting_user: sender(),
        },
    );
    review
}

/// The session wakes for the events waiting in the outbox, as the
/// `requests`th prompt, and the agent answers it with `reply`.
async fn woken_and_answered(
    service: &TestHarness,
    repo: &InMemoryAgentSessionRepo,
    container: &ContainerMock,
    turns: &mut TurnSignals,
    id: AgentSessionId,
    requests: usize,
    reply: &str,
) -> agent_session_core::model::TurnPrompter {
    let woken = woken_prompter(service, repo, container, id, requests).await;
    answers(container, reply).await;
    turns.settled(id).await;
    woken
}

fn acts_for_the_owner(prompter: &agent_session_core::model::TurnPrompter) {
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::Program,
        "the owner's access, never the owner's word"
    );
    assert_eq!(prompter.acting_user(), Some(&sender()));
}

fn acts_for_nobody(prompter: &agent_session_core::model::TurnPrompter) {
    assert_eq!(
        prompter.kind,
        agent_session_core::model::PrompterKind::System
    );
    assert!(prompter.acting_user().is_none());
}

/// The reported sequence: the owner's turn offered a connect card, the owner
/// asked twice more (the second drafted an email), approved the draft on its
/// card, and only then connected the app. The approval's wake acts for the
/// owner, and so does the connection's.
#[tokio::test]
async fn an_app_connected_after_the_owner_approved_a_draft_acts_for_the_owner() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    for (requests, prompt) in [(4, "and the other page?"), (5, "draft an email about it")] {
        prompted_and_answered(
            &service,
            &container,
            &mut turns,
            id,
            owners_prompt(prompt),
            requests,
            "Done.",
        )
        .await;
    }
    let review = presented_review(&outbox, &repo, id).await;
    review_decided(&outbox, id, review, &sender()).await;
    let approved =
        woken_and_answered(&service, &repo, &container, &mut turns, id, 6, "Sent.").await;
    acts_for_the_owner(&approved);
    app_connected(&outbox, id).await;
    let connected = woken_prompter(&service, &repo, &container, id, 7).await;
    acts_for_the_owner(&connected);
    assert_eq!(service.inner.busy.turn(id).unwrap().actor, Some(sender()));
}

/// The owner approved a draft their own turn asked for: the agent's calls
/// after the approval run with the owner's access instead of each waiting
/// for the owner's approval again.
#[tokio::test]
async fn a_review_the_owner_decided_acts_for_the_owner() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, "Here is the draft.").await;
    turns.settled(id).await;
    let review = presented_review(&outbox, &repo, id).await;
    review_decided(&outbox, id, review, &sender()).await;
    let approved = woken_prompter(&service, &repo, &container, id, 4).await;
    acts_for_the_owner(&approved);
    assert_eq!(service.inner.busy.turn(id).unwrap().actor, Some(sender()));
}

/// The import plan the owner's turn asked for is ready: the wake acts for
/// the owner.
#[tokio::test]
async fn an_import_planned_for_the_owner_acts_for_the_owner() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, "Planning it now.").await;
    turns.settled(id).await;
    let review = presented_review(&outbox, &repo, id).await;
    event(&outbox, id, review, true).await;
    acts_for_the_owner(&woken_prompter(&service, &repo, &container, id, 4).await);
}

/// A review somebody else decided is not the owner's click: its wake acts
/// for nobody, and its turn breaks the chain to the owner's card.
#[tokio::test]
async fn a_review_someone_else_decided_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    let review = presented_review(&outbox, &repo, id).await;
    review_decided(&outbox, id, review, &staff_sender()).await;
    let decided = woken_and_answered(&service, &repo, &container, &mut turns, id, 4, "Sent.").await;
    acts_for_nobody(&decided);
    app_connected(&outbox, id).await;
    acts_for_nobody(&woken_prompter(&service, &repo, &container, id, 5).await);
}

/// The owner decided a draft somebody else's turn asked for: the owner's
/// click is not their word on what that person asked, so it acts for nobody.
#[tokio::test]
async fn the_owner_deciding_a_draft_someone_else_asked_for_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, "Hello.").await;
    turns.settled(id).await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        forward_message("draft a reply for me"),
        4,
        "Here is the draft.",
    )
    .await;
    let review = presented_review(&outbox, &repo, id).await;
    review_decided(&outbox, id, review, &sender()).await;
    acts_for_nobody(&woken_prompter(&service, &repo, &container, id, 5).await);
}

/// The owner's review decision woke the session together with another event:
/// that turn is not only the owner's click, so it acts for nobody and breaks
/// the chain to the owner's card.
#[tokio::test]
async fn an_owners_review_batched_with_another_event_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    let review = presented_review(&outbox, &repo, id).await;
    review_decided(&outbox, id, review, &sender()).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    let woken = woken_and_answered(&service, &repo, &container, &mut turns, id, 4, "Sent.").await;
    acts_for_nobody(&woken);
    app_connected(&outbox, id).await;
    acts_for_nobody(&woken_prompter(&service, &repo, &container, id, 5).await);
}

/// The owner's review turn is passed over, but not somebody else's turn
/// before it: the owner's card was followed by another person's prompt, so
/// the connection acts for nobody.
#[tokio::test]
async fn an_owners_review_after_someone_elses_turn_still_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    prompted_and_answered(
        &service,
        &container,
        &mut turns,
        id,
        forward_message("list my spaces"),
        4,
        "Here are the spaces.",
    )
    .await;
    review_decided(&outbox, id, Uuid::now_v7(), &sender()).await;
    woken_and_answered(&service, &repo, &container, &mut turns, id, 5, "Sent.").await;
    app_connected(&outbox, id).await;
    acts_for_nobody(&woken_prompter(&service, &repo, &container, id, 6).await);
}

/// A card in the reply to a wake that acted for nobody (here, a review the
/// harness cannot trace) is not the owner's: connecting from it acts for
/// nobody.
#[tokio::test]
async fn a_card_offered_by_a_wake_that_acted_for_nobody_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, "Here are your tasks.").await;
    turns.settled(id).await;
    review_decided(&outbox, id, Uuid::now_v7(), &sender()).await;
    let woken = woken_and_answered(
        &service,
        &repo,
        &container,
        &mut turns,
        id,
        4,
        ASKS_FOR_CONFLUENCE,
    )
    .await;
    acts_for_nobody(&woken);
    app_connected(&outbox, id).await;
    acts_for_nobody(&woken_prompter(&service, &repo, &container, id, 5).await);
}

/// Any other system turn right before the connection is not passed over:
/// the connection acts for nobody.
#[tokio::test]
async fn an_app_connected_right_after_another_system_turn_acts_for_nobody() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = owner_session_answered(&service, &containers, id, ASKS_FOR_CONFLUENCE).await;
    turns.settled(id).await;
    event(&outbox, id, Uuid::now_v7(), true).await;
    woken_and_answered(&service, &repo, &container, &mut turns, id, 4, "Planned.").await;
    app_connected(&outbox, id).await;
    acts_for_nobody(&woken_prompter(&service, &repo, &container, id, 5).await);
}

#[test]
fn connect_buttons_reads_each_buttons_app() {
    assert_eq!(
        crate::app_connections::connect_buttons(&format!(
            "{ASKS_FOR_CONFLUENCE} or <m-connect-app>{{\"appSlug\":\"confluence_data_center\"}}</m-connect-app> <m-connect-app>not json</m-connect-app>"
        )),
        vec!["confluence".to_owned(), "confluence_data_center".to_owned()]
    );
}

#[tokio::test]
async fn wake_notifications_delivers_durable_subagent_completion_without_recover_sweep() {
    let outbox = Arc::new(Outbox::default());
    let ((service, _, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;

    outbox
        .enqueue(
            PendingNotification::new(ProduceNotification {
                session_id: id,
                event: NotificationEvent::SubagentFinished {
                    run_id: Uuid::now_v7(),
                    finished: agent_runtime_protocol_core::notification::SubagentFinished {
                        title: "Research".into(),
                        status: "completed".into(),
                        summary: "Done.".into(),
                        model: "google/gemini-4-hydrogen".into(),
                    },
                },
                dedupe_key: None,
                wake: true,
            })
            .unwrap(),
        )
        .await
        .unwrap();

    // Push-wake directly without ever calling `recover_notifications()`.
    service.wake_notifications(id);
    container.agent().wait_for_requests(4).await;
    assert_eq!(prompts(&container.agent()).len(), 2);
}

/// A subagent the parent delegated to in its turn can finish while that turn
/// is still answering. The push wake then lands on a busy session and must
/// not be lost: the parent's turn ending dispatches the held result as the
/// next turn, with no recovery sweep.
#[tokio::test]
async fn subagent_completion_pushed_during_the_delegating_turn_runs_after_it() {
    let outbox = Arc::new(Outbox::default());
    let ((service, _, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());
    let id = AgentSessionId::new();
    let container = live_session(&service, &containers, id).await;
    turns.settled(id).await;

    service
        .execute(id, HarnessCommand::Deliver(owners_prompt("delegate this")))
        .await
        .unwrap();
    container.agent().wait_for_requests(4).await;
    assert_eq!(prompts(&container.agent()).len(), 2);

    outbox
        .enqueue(
            PendingNotification::new(ProduceNotification {
                session_id: id,
                event: NotificationEvent::SubagentFinished {
                    run_id: Uuid::now_v7(),
                    finished: agent_runtime_protocol_core::notification::SubagentFinished {
                        title: "Research".into(),
                        status: "completed".into(),
                        summary: "Done.".into(),
                        model: "google/gemini-4-hydrogen".into(),
                    },
                },
                dedupe_key: None,
                wake: true,
            })
            .unwrap(),
        )
        .await
        .unwrap();
    service.wake_notifications(id);
    // The drain runs on the session's worker behind the busy turn.
    service
        .execute(id, HarnessCommand::DrainNotifications)
        .await
        .unwrap();
    assert_eq!(
        prompts(&container.agent()).len(),
        2,
        "the busy delegating turn is not overlapped"
    );

    container.agent().completes_prompt().await;
    turns.settled(id).await;
    container.agent().wait_for_requests(5).await;
    let prompts = prompts(&container.agent());
    assert_eq!(prompts.len(), 3, "the parent answers the finished subagent");
    let input = container
        .agent()
        .received_frames()
        .iter()
        .rev()
        .find_map(|frame| input_from_runtime(&ToRuntimeMessage::Acp(AcpMessage(frame.clone()))))
        .expect("the parent's next turn carries the subagent result");
    assert!(input.system_turn);
    assert!(matches!(
        input.notifications.as_slice(),
        [notification] if matches!(notification.event, NotificationEvent::SubagentFinished { .. })
    ));
}

#[tokio::test]
async fn recover_notifications_partial_page_does_not_starve_older_sessions_when_newer_uuid_arrives()
{
    let outbox = Arc::new(Outbox::default());
    let ((service, _, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());

    let older = AgentSessionId::new_from_uuid(Uuid::from_u128(10));
    let middle = AgentSessionId::new_from_uuid(Uuid::from_u128(20));
    let newer = AgentSessionId::new_from_uuid(Uuid::from_u128(30));

    let older_container = live_session(&service, &containers, older).await;
    turns.settled(older).await;

    // Tick 1 sees a partial page (< 100): `[older, middle]` where `older` is
    // currently busy (active prompt) and `middle` is unreachable.
    service
        .execute(older, HarnessCommand::Deliver(owners_prompt("busy turn")))
        .await
        .unwrap();
    older_container.agent().wait_for_requests(4).await;
    event(&outbox, older, Uuid::now_v7(), true).await;
    event(&outbox, middle, Uuid::now_v7(), true).await;
    service.recover_notifications().await.unwrap();

    // Finish `older`'s turn and its coalesced notification turn so `older` is
    // idle again, then enqueue a fresh event for `older` alongside a newer
    // UUID session `newer > middle`.
    older_container.agent().completes_prompt().await;
    turns.settled(older).await;
    older_container.agent().wait_for_requests(5).await;
    older_container.agent().completes_prompt().await;
    turns.settled(older).await;

    event(&outbox, older, Uuid::now_v7(), true).await;
    event(&outbox, newer, Uuid::now_v7(), true).await;

    // Tick 2 must NOT skip `older` just because `newer > middle` appeared!
    service.recover_notifications().await.unwrap();
    older_container.agent().wait_for_requests(6).await;
    assert_eq!(prompts(&older_container.agent()).len(), 4);
}

#[tokio::test(start_paused = true)]
async fn recover_notifications_blocked_worker_does_not_stall_subsequent_ticks() {
    let outbox = Arc::new(Outbox::default());
    let ((service, _, containers, _, _), mut turns) = harness_with_outbox(outbox.clone());

    let blocked = AgentSessionId::new_from_uuid(Uuid::from_u128(1));
    let blocked_open = service.enqueue(blocked, HarnessCommand::Open(open_command()), true);
    containers.first_spawned().await;

    let first = AgentSessionId::new();
    let first_open = service.enqueue(first, HarnessCommand::Open(open_command()), true);
    let first_container = containers.wait_for_spawn(first).await;
    complete_handshake(&first_container).await;
    first_open.await.unwrap();
    turns.settled(first).await;

    let second = AgentSessionId::new();
    let second_open = service.enqueue(second, HarnessCommand::Open(open_command()), true);
    let second_container = containers.wait_for_spawn(second).await;
    complete_handshake(&second_container).await;
    second_open.await.unwrap();
    turns.settled(second).await;

    // Tick 1 hits the 500ms per-tick budget for newly-started `blocked`, while
    // delivering `first`.
    event(&outbox, blocked, Uuid::now_v7(), true).await;
    event(&outbox, first, Uuid::now_v7(), true).await;
    let tick1_start = tokio::time::Instant::now();
    service.recover_notifications().await.unwrap();
    assert!(
        tick1_start.elapsed() < std::time::Duration::from_secs(1),
        "per-tick budget must stay strictly below the 2s recovery interval"
    );
    assert_eq!(prompts(&first_container.agent()).len(), 2);
    // Complete `first`'s delivered notification turn so the test Outbox's
    // single active lease slot is freed before Tick 2 claims `second`.
    first_container.agent().completes_prompt().await;
    turns.settled(first).await;
    let retained = service.inner.notification_drains.lock().await[&blocked].clone();

    // Tick 2: `blocked` is STILL stuck, while `second` gets a new event.
    // Tick 2 must deliver `second` without blocking on the already-stuck
    // `blocked` drain.
    event(&outbox, second, Uuid::now_v7(), true).await;
    let tick2_start = tokio::time::Instant::now();
    service.recover_notifications().await.unwrap();
    assert!(
        tick2_start.elapsed() < std::time::Duration::from_millis(100),
        "already-blocked session must not stall subsequent ticks: elapsed={:?}",
        tick2_start.elapsed()
    );
    assert_eq!(prompts(&second_container.agent()).len(), 2);
    assert!(retained.ptr_eq(&service.inner.notification_drains.lock().await[&blocked]));

    complete_handshake(&containers.container(blocked).unwrap()).await;
    blocked_open.await.unwrap();
}

/// A wake drains through the queue without its staff gate: a sandboxed coder
/// session owned outside Macro staff must still not have its sandbox brought
/// back to answer one.
#[tokio::test]
async fn a_wake_never_resumes_a_coder_session_owned_outside_staff() {
    let outbox = Arc::new(Outbox::default());
    let ((service, repo, containers, _, _), _turns) = harness_with_outbox(outbox.clone());
    let id =
        disconnected_session_owned_by(&repo, &containers, model_owner::Owner::User(sender())).await;
    event(&outbox, id, Uuid::now_v7(), true).await;

    let _ = service.recover_notifications().await;
    // Serialized behind the wake's dispatch on the session's worker.
    let _ = service
        .execute(id, HarnessCommand::DrainNotifications)
        .await;

    assert_eq!(containers.resumed(), 0);
    assert_eq!(containers.spawned(), 1, "only the original sandbox");
    // Settled once, not released to be claimed and refused on every tick.
    assert_eq!(
        outbox.completed.lock().unwrap().as_slice(),
        &[NotificationOutcome::Noop]
    );
    assert!(
        outbox.pending_sessions(None).await.unwrap().is_empty(),
        "the wake is no longer pending"
    );
}
