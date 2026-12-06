use super::super::test_support::*;
use super::*;
use entity_access_core::models::{
    AccessLevel, BotReceiptAuth, BotReceiptScope, Entity, EntityAccessAuth, EntityPermission,
};
use serde_json::json;

async fn dispatch(
    service: &impl EventRunDispatch,
    pending: PendingEventRun,
) -> Result<DispatchResult, Report> {
    service.dispatch(pending, std::future::pending()).await
}

#[tokio::test]
async fn shutdown_before_claim_leaves_work_pending() {
    let (repo, access, executor, pending) = setup();
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT);
    assert_eq!(
        service
            .dispatch(pending, std::future::ready(()))
            .await
            .unwrap(),
        DispatchResult::NotStarted
    );
    assert!(repo.0.lock().unwrap().started.is_empty());
    assert_eq!(repo.0.lock().unwrap().pending.len(), 1);
    assert!(executor.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn access_revoked_after_admission_cancels_without_execution() {
    let (repo, access, executor, pending) = setup();
    *access.denied.lock().unwrap() = true;
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT);
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::AccessDenied)
    );
    assert!(executor.calls.lock().unwrap().is_empty());
    assert!(repo.0.lock().unwrap().started.is_empty());
}

#[tokio::test]
async fn owners_outside_the_rollout_are_cancelled_before_authorization() {
    let (repo, access, executor, pending) = setup();
    let service =
        EventDispatchService::new(repo, access.clone(), executor.clone(), Rollout(Some(false)));
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::NotEnabled)
    );
    assert!(access.calls.lock().unwrap().is_empty());
    assert!(executor.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unreadable_rollout_retries_then_cancels() {
    let (repo, access, executor, mut pending) = setup();
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), Rollout(None));
    assert!(dispatch(&service, pending.clone()).await.is_err());
    assert_eq!(repo.0.lock().unwrap().pending.len(), 1);

    pending.admitted_at = Utc::now() - CONDITION_RETRY_WINDOW - chrono::Duration::seconds(1);
    repo.0.lock().unwrap().pending[0].admitted_at = pending.admitted_at;
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::NotEnabled)
    );
    assert!(executor.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn non_user_owner_never_reaches_authorization_or_execution() {
    let (repo, access, executor, pending) = setup();
    repo.0.lock().unwrap().configurations[0].owner = Owner::Team(generate_uuid_v7());
    let service = EventDispatchService::new(repo, access.clone(), executor.clone(), ROLLED_OUT);
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::NotUserOwned)
    );
    assert!(access.calls.lock().unwrap().is_empty());
    assert!(executor.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn deletion_trigger_change_disable_and_reenable_cancel_obsolete_work() {
    for change in 0..5 {
        let (repo, access, executor, pending) = setup();
        let reason = {
            let mut state = repo.0.lock().unwrap();
            match change {
                // Deletion or a switch to cron returns no event configuration.
                0 | 1 => {
                    state.configurations.clear();
                    CancellationReason::Superseded
                }
                2 => {
                    state.configurations[0].enabled = false;
                    CancellationReason::Disabled
                }
                3 => {
                    // Re-enabled actions have a new revision even with identical filters.
                    state.configurations[0].revision = pending.revision.next().unwrap();
                    CancellationReason::Superseded
                }
                _ => {
                    state.configurations[0].filters =
                        serde_json::from_value(json!([{"events":["channel.created"]}])).unwrap();
                    CancellationReason::Superseded
                }
            }
        };
        let service = EventDispatchService::new(repo, access, executor.clone(), ROLLED_OUT);
        assert_eq!(
            dispatch(&service, pending).await.unwrap(),
            DispatchResult::Cancelled(reason)
        );
        assert!(executor.calls.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn transient_prestart_errors_leave_pending_but_failed_execution_is_terminal() {
    let (repo, access, executor, pending) = setup();
    let service =
        EventDispatchService::new(repo.clone(), access.clone(), executor.clone(), ROLLED_OUT);
    *access.unavailable.lock().unwrap() = true;
    assert!(dispatch(&service, pending.clone()).await.is_err());
    *access.unavailable.lock().unwrap() = false;
    repo.0.lock().unwrap().fail_claim = true;
    assert!(dispatch(&service, pending.clone()).await.is_err());
    assert_eq!(repo.0.lock().unwrap().pending.len(), 1);
    assert!(executor.calls.lock().unwrap().is_empty());
    repo.0.lock().unwrap().fail_claim = false;
    executor
        .outcomes
        .lock()
        .unwrap()
        .push_back(EventRunOutcome::Failed);
    assert_eq!(
        dispatch(&service, pending.clone()).await.unwrap(),
        DispatchResult::Finished(FinalizationResult::Finalized)
    );
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::NotStarted
    );
    assert_eq!(executor.calls.lock().unwrap().len(), 1);
    assert_eq!(
        repo.0.lock().unwrap().finished[0].1,
        EventRunOutcome::Failed
    );
}

#[tokio::test]
async fn poststart_bookkeeping_failure_is_reconciled_without_reexecution() {
    let (repo, access, executor, pending) = setup();
    repo.0.lock().unwrap().fail_finalize = true;
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT);
    assert!(dispatch(&service, pending.clone()).await.is_err());
    assert!(
        service
            .pending(10.try_into().unwrap())
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        dispatch(&service, pending.clone()).await.unwrap(),
        DispatchResult::NotStarted
    );
    assert_eq!(service.reconcile(10.try_into().unwrap()).await.unwrap(), 0);
    repo.0.lock().unwrap().started[0].2 = Utc::now() - chrono::Duration::seconds(1);
    assert_eq!(service.reconcile(10.try_into().unwrap()).await.unwrap(), 1);
    assert_eq!(
        repo.0.lock().unwrap().finished[0].1,
        EventRunOutcome::Interrupted
    );
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::NotStarted
    );
    assert_eq!(executor.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn claim_race_never_executes_but_disable_after_start_does_not_undo_run() {
    let (repo, access, executor, pending) = setup();
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT);
    repo.0.lock().unwrap().lose_claim = true;
    assert_eq!(
        dispatch(&service, pending.clone()).await.unwrap(),
        DispatchResult::NotStarted
    );
    assert!(executor.calls.lock().unwrap().is_empty());
    repo.0.lock().unwrap().lose_claim = false;
    repo.0.lock().unwrap().disable_after_claim = true;
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Finished(FinalizationResult::Finalized)
    );
    assert!(!repo.0.lock().unwrap().configurations[0].enabled);
    assert_eq!(executor.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn two_events_queue_during_execution_then_failure_does_not_block_next() {
    let (repo, access, executor, first) = setup();
    let configuration = repo.0.lock().unwrap().configurations[0].clone();
    let authorized = AuthorizedEventRun::prepare(
        first.clone(),
        &configuration,
        capability(user(), &first.event),
    )
    .unwrap();
    let now = Utc::now();
    let started = repo
        .claim(
            authorized,
            ClaimToken::generate(),
            now,
            now + MAX_ACTION_TIME,
        )
        .await
        .unwrap()
        .unwrap();
    let second = pending(&configuration);
    let third = pending(&configuration);
    repo.admit(second.action_id, second.revision, &second.event)
        .await
        .unwrap();
    repo.admit(third.action_id, third.revision, &third.event)
        .await
        .unwrap();
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT);
    assert!(
        service
            .pending(10.try_into().unwrap())
            .await
            .unwrap()
            .is_empty()
    );
    repo.finalize(FinalizeEventRun {
        key: first.key(),
        token: started.token,
        finished_at: now,
        execution: EventExecutionResult {
            outcome: EventRunOutcome::Failed,
            record: None,
        },
    })
    .await
    .unwrap();
    executor
        .outcomes
        .lock()
        .unwrap()
        .push_back(EventRunOutcome::Failed);
    let page = service.pending(10.try_into().unwrap()).await.unwrap();
    assert_eq!(page[0].key(), second.key());
    dispatch(&service, page[0].clone()).await.unwrap();
    let page = service.pending(10.try_into().unwrap()).await.unwrap();
    assert_eq!(page[0].key(), third.key());
    dispatch(&service, page[0].clone()).await.unwrap();
    assert_eq!(
        *executor.calls.lock().unwrap(),
        vec![second.key(), third.key()]
    );
    assert_eq!(
        repo.0.lock().unwrap().finished[2].1,
        EventRunOutcome::Succeeded
    );
}

#[test]
fn preparation_binds_receipt_to_authenticated_owner_entity_and_kind() {
    let configuration = configuration();
    let pending = pending(&configuration);
    for auth in [
        EntityAccessAuth::Internal,
        EntityAccessAuth::Unauthenticated,
        EntityAccessAuth::Authenticated(
            MacroUserIdStr::parse_from_str("macro|other@macro.com").unwrap(),
        ),
        EntityAccessAuth::Bot(BotReceiptAuth::new(
            entity_access_core::models::BotIdStr::parse_from_str(
                "bot|01900000-0000-7000-8000-000000000004",
            )
            .unwrap(),
            BotReceiptScope::User {
                acting_user: user(),
            },
        )),
    ] {
        let receipt = EntityAccessReceipt::try_new(
            auth,
            Entity {
                entity_id: pending.event.entity_id().unwrap().to_string(),
                entity_type: EntityType::Document,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        )
        .unwrap();
        assert!(matches!(
            AuthorizedEventRun::prepare(
                pending.clone(),
                &configuration,
                EventAccessCapability::Document(receipt)
            ),
            Err(CancellationReason::AccessDenied)
        ));
    }
    for (id, kind) in [
        (generate_uuid_v7(), EntityType::Document),
        (pending.event.entity_id().unwrap(), EntityType::Chat),
    ] {
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            user(),
            Entity {
                entity_id: id.to_string(),
                entity_type: kind,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        )
        .unwrap();
        assert!(
            AuthorizedEventRun::prepare(
                pending.clone(),
                &configuration,
                EventAccessCapability::Document(receipt)
            )
            .is_err()
        );
    }
    assert!(
        AuthorizedEventRun::prepare(
            pending.clone(),
            &configuration,
            capability(user(), &pending.event)
        )
        .is_ok()
    );
    let mut channel = pending.clone();
    channel.event = serde_json::from_value(json!({"event_id": generate_uuid_v7(), "event_name":"channel.created", "entity_id": pending.event.entity_id(), "message_id":null})).unwrap();
    assert!(
        AuthorizedEventRun::prepare(
            channel.clone(),
            &configuration,
            capability(user(), &pending.event)
        )
        .is_err()
    );
    assert!(
        AuthorizedEventRun::prepare(
            channel.clone(),
            &configuration,
            capability(user(), &channel.event)
        )
        .is_ok()
    );
}

fn conditional(repo: &Repo, filters: serde_json::Value) {
    repo.0.lock().unwrap().configurations[0].filters = serde_json::from_value(filters).unwrap();
}

fn probability(value: f32) -> jev_classifier_core::Probability {
    jev_classifier_core::Probability::new(value).unwrap()
}

fn unmet(item: Option<crate::models::RunItem>) -> ConditionVerdict {
    ConditionVerdict::NotMet {
        probability: probability(0.25),
        item,
    }
}

fn skipped_condition(repo: &Repo) -> serde_json::Value {
    let state = repo.0.lock().unwrap();
    assert_eq!(state.history.len(), 1);
    state.history[0].result["condition"].clone()
}

#[tokio::test]
async fn unmet_condition_skips_with_history_and_never_executes() {
    let (repo, access, executor, pending) = setup();
    conditional(
        &repo,
        json!([{"events":["document.updated"], "condition":"Is this urgent?"}]),
    );
    let conditions = Arc::new(Conditions::default());
    conditions
        .verdicts
        .lock()
        .unwrap()
        .push_back(Ok(unmet(Some(crate::models::RunItem {
            kind: "document".into(),
            title: "Roadmap".into(),
            from: None,
        }))));
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT)
        .with_conditions(conditions.clone());

    assert_eq!(
        dispatch(&service, pending.clone()).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::ConditionNotMet)
    );

    assert!(executor.calls.lock().unwrap().is_empty());
    assert_eq!(
        conditions.calls.lock().unwrap().as_slice(),
        [vec![
            jev_classifier_core::YesNoQuestion::try_from("Is this urgent?").unwrap()
        ]]
    );
    assert_eq!(
        skipped_condition(&repo),
        json!({"status": "not_met", "probability": 0.25})
    );
    let state = repo.0.lock().unwrap();
    assert!(state.pending.is_empty());
    assert!(state.history[0].is_success);
    assert_eq!(state.history[0].action_id, pending.action_id);
    assert_eq!(state.history[0].resource_id, None);
    let run = &state.history[0].result["run"];
    assert_eq!(run["at"], json!(pending.event.event_id().published_at()));
    assert_eq!(
        run["started_by"],
        json!({
            "kind": "event",
            "event": pending.event.event_name().as_str(),
            "entity_id": pending.event.entity_id().map(|id| id.to_string()),
            "item": {"kind": "document", "title": "Roadmap"},
        })
    );
    assert!(run.get("previous_at").is_none());
    // The check's AI is recorded under the skipped run's id.
    let usages = conditions.usages.lock().unwrap();
    assert_eq!(usages[0].routine_id, pending.action_id);
    assert_eq!(usages[0].root_id, pending.action_id);
    assert_eq!(usages[0].run_id, state.history[0].id);
}

#[tokio::test]
async fn met_condition_runs_normally() {
    let (repo, access, executor, pending) = setup();
    conditional(
        &repo,
        json!([{"events":["document.updated"], "condition":"Is this urgent?"}]),
    );
    let conditions = Arc::new(Conditions::default());
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT)
        .with_conditions(conditions.clone());

    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Finished(FinalizationResult::Finalized)
    );

    assert_eq!(conditions.calls.lock().unwrap().len(), 1);
    assert_eq!(executor.calls.lock().unwrap().len(), 1);
    assert!(repo.0.lock().unwrap().history.is_empty());
    // The check's AI is recorded under the id the run then claims with.
    assert_eq!(
        conditions.usages.lock().unwrap()[0].run_id,
        Some(executor.tokens.lock().unwrap()[0].as_uuid())
    );
}

#[tokio::test]
async fn a_sub_routines_condition_check_totals_under_its_parent() {
    let (repo, access, executor, pending) = setup();
    conditional(
        &repo,
        json!([{"events":["document.updated"], "condition":"Is this urgent?"}]),
    );
    let parent = macro_uuid::generate_uuid_v7();
    repo.0.lock().unwrap().configurations[0].parent_id = Some(parent);
    let conditions = Arc::new(Conditions::default());
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT)
        .with_conditions(conditions.clone());

    dispatch(&service, pending.clone()).await.unwrap();

    let usages = conditions.usages.lock().unwrap();
    assert_eq!(usages[0].routine_id, pending.action_id);
    assert_eq!(usages[0].root_id, parent);
}

#[tokio::test]
async fn a_matching_filter_without_a_condition_skips_the_check() {
    for filters in [
        json!([{"events":["document.updated", "channel.created"]}]),
        json!([
            {"events":["document.updated"], "condition":"Is this urgent?"},
            {"events":["document.updated"]}
        ]),
        // Only a filter that matches the event contributes its condition.
        json!([
            {"events":["document.updated"]},
            {"events":["channel.created"], "condition":"Is this urgent?"}
        ]),
    ] {
        let (repo, access, executor, pending) = setup();
        conditional(&repo, filters.clone());
        let conditions = Arc::new(Conditions::default());
        let service = EventDispatchService::new(repo, access, executor.clone(), ROLLED_OUT)
            .with_conditions(conditions.clone());

        assert_eq!(
            dispatch(&service, pending).await.unwrap(),
            DispatchResult::Finished(FinalizationResult::Finalized),
            "{filters}"
        );
        assert!(conditions.calls.lock().unwrap().is_empty(), "{filters}");
        assert_eq!(executor.calls.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn every_matching_condition_is_asked_once() {
    let (repo, access, executor, pending) = setup();
    conditional(
        &repo,
        json!([
            {"events":["document.updated"], "condition":"Is this urgent?"},
            {"events":["document.updated", "channel.created"], "condition":"Is this urgent?"},
            {"events":["document.updated"], "condition":"Is it about billing?"}
        ]),
    );
    let conditions = Arc::new(Conditions::default());
    let service = EventDispatchService::new(repo, access, executor, ROLLED_OUT)
        .with_conditions(conditions.clone());

    dispatch(&service, pending).await.unwrap();

    let asked = conditions.calls.lock().unwrap();
    assert_eq!(
        asked[0]
            .iter()
            .map(|question| question.as_str())
            .collect::<Vec<_>>(),
        ["Is it about billing?", "Is this urgent?"]
    );
}

#[tokio::test]
async fn unavailable_condition_retries_within_the_window_then_skips() {
    let (repo, access, executor, mut pending) = setup();
    conditional(
        &repo,
        json!([{"events":["document.updated"], "condition":"Is this urgent?"}]),
    );
    let conditions = Arc::new(Conditions::default());
    conditions.verdicts.lock().unwrap().extend([
        Err(ConditionError::Transient(rootcause::report!("jev down"))),
        Err(ConditionError::Transient(rootcause::report!("jev down"))),
    ]);
    let service = EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT)
        .with_conditions(conditions);

    assert!(dispatch(&service, pending.clone()).await.is_err());
    assert_eq!(repo.0.lock().unwrap().pending.len(), 1);
    assert!(repo.0.lock().unwrap().history.is_empty());

    pending.admitted_at = Utc::now() - CONDITION_RETRY_WINDOW - chrono::Duration::seconds(1);
    repo.0.lock().unwrap().pending[0].admitted_at = pending.admitted_at;
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::ConditionUnavailable)
    );
    assert!(executor.calls.lock().unwrap().is_empty());
    assert_eq!(skipped_condition(&repo), json!({"status": "unavailable"}));
    let state = repo.0.lock().unwrap();
    assert!(!state.history[0].is_success);
    let started_by = &state.history[0].result["run"]["started_by"];
    assert_eq!(started_by["kind"], "event");
    assert!(started_by.get("item").is_none());
}

#[tokio::test]
async fn rejected_or_unconfigured_conditions_skip_immediately() {
    for configured in [true, false] {
        let (repo, access, executor, pending) = setup();
        conditional(
            &repo,
            json!([{"events":["document.updated"], "condition":"Is this urgent?"}]),
        );
        let result = if configured {
            let conditions = Arc::new(Conditions::default());
            conditions
                .verdicts
                .lock()
                .unwrap()
                .push_back(Err(ConditionError::Permanent(rootcause::report!(
                    "rejected"
                ))));
            let service =
                EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT)
                    .with_conditions(conditions);
            dispatch(&service, pending).await
        } else {
            let service =
                EventDispatchService::new(repo.clone(), access, executor.clone(), ROLLED_OUT);
            dispatch(&service, pending).await
        };

        assert_eq!(
            result.unwrap(),
            DispatchResult::Cancelled(CancellationReason::ConditionUnavailable),
            "configured: {configured}"
        );
        assert!(executor.calls.lock().unwrap().is_empty());
        assert_eq!(skipped_condition(&repo), json!({"status": "unavailable"}));
    }
}

#[tokio::test]
async fn email_label_runs_wait_for_their_own_rollout() {
    let (repo, access, executor, pending) = setup();
    let service = EventDispatchService::new(
        repo.clone(),
        access.clone(),
        executor.clone(),
        EmailLabelsOff,
    );
    assert_ne!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::NotEnabled)
    );

    let mut config = configuration();
    config.filters = serde_json::from_value(json!([{ "events": ["email.labeled"] }])).unwrap();
    let labeled: EventReference = serde_json::from_value(json!({
        "event_id": generate_uuid_v7(), "event_name": "email.labeled",
        "entity_id": generate_uuid_v7(), "message_id": null,
        "labels_gained": [generate_uuid_v7()],
    }))
    .unwrap();
    let pending = PendingEventRun {
        action_id: config.action_id,
        revision: config.revision,
        event: labeled,
        admitted_at: Utc::now(),
        traceparent: None,
    };
    repo.0.lock().unwrap().configurations.push(config);
    repo.0.lock().unwrap().pending.push(pending.clone());
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::NotEnabled)
    );
}

#[tokio::test]
async fn without_their_rollout_label_filters_leave_a_receipt_condition_in_place() {
    let mut config = configuration();
    config.filters = serde_json::from_value(json!([
        { "events": ["email.message_received"], "condition": "Is this an invoice?" },
        { "events": ["email.labeled"] },
    ]))
    .unwrap();
    let received: EventReference = serde_json::from_value(json!({
        "event_id": generate_uuid_v7(), "event_name": "email.message_received",
        "entity_id": generate_uuid_v7(), "message_id": generate_uuid_v7(),
        "labels_gained": [generate_uuid_v7()],
    }))
    .unwrap();
    for (labels_on, asked) in [(false, true), (true, false)] {
        let (repo, access, executor, _) = setup();
        let pending = PendingEventRun {
            action_id: config.action_id,
            revision: config.revision,
            event: received.clone(),
            admitted_at: Utc::now(),
            traceparent: None,
        };
        repo.0.lock().unwrap().configurations = vec![config.clone()];
        repo.0.lock().unwrap().pending = vec![pending.clone()];
        let conditions = Arc::new(Conditions::default());
        conditions
            .verdicts
            .lock()
            .unwrap()
            .push_back(Ok(unmet(None)));
        let result = if labels_on {
            let service = EventDispatchService::new(repo, access, executor, ROLLED_OUT)
                .with_conditions(conditions.clone());
            dispatch(&service, pending).await.unwrap()
        } else {
            let service = EventDispatchService::new(repo, access, executor, EmailLabelsOff)
                .with_conditions(conditions.clone());
            dispatch(&service, pending).await.unwrap()
        };
        assert_eq!(
            !conditions.calls.lock().unwrap().is_empty(),
            asked,
            "labels on: {labels_on}"
        );
        assert_eq!(
            result == DispatchResult::Cancelled(CancellationReason::ConditionNotMet),
            asked,
            "labels on: {labels_on}"
        );
    }
}

#[tokio::test]
async fn without_their_rollout_label_runs_keep_their_inbox_for_receipt_filters() {
    const INBOX: &str = "01900000-0000-7000-8000-0000000000a1";
    const ELSEWHERE: &str = "01900000-0000-7000-8000-0000000000a2";
    let received = |inbox: &str| -> EventReference {
        serde_json::from_value(json!({
            "event_id": generate_uuid_v7(), "event_name": "email.message_received",
            "entity_id": generate_uuid_v7(), "message_id": generate_uuid_v7(),
            "labels_gained": [generate_uuid_v7()], "inbox": inbox,
        }))
        .unwrap()
    };
    let filters = json!([
        { "events": ["email.message_received"], "inboxes": [INBOX], "condition": "Is this an invoice?" },
        { "events": ["email.message_received"], "inboxes": [ELSEWHERE] },
        { "events": ["email.labeled"] },
    ]);
    // Into the inbox with a condition: the other inbox's filter adds nothing.
    let (repo, access, executor, _) = setup();
    let mut config = configuration();
    config.filters = serde_json::from_value(filters.clone()).unwrap();
    let pending = PendingEventRun {
        action_id: config.action_id,
        revision: config.revision,
        event: received(INBOX),
        admitted_at: Utc::now(),
        traceparent: None,
    };
    repo.0.lock().unwrap().configurations = vec![config.clone()];
    repo.0.lock().unwrap().pending = vec![pending.clone()];
    let conditions = Arc::new(Conditions::default());
    conditions
        .verdicts
        .lock()
        .unwrap()
        .push_back(Ok(unmet(None)));
    let service = EventDispatchService::new(repo, access, executor, EmailLabelsOff)
        .with_conditions(conditions.clone());
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::ConditionNotMet)
    );

    // Into an inbox no receipt filter picks: only the label filter took it.
    let (repo, access, executor, _) = setup();
    let pending = PendingEventRun {
        action_id: config.action_id,
        revision: config.revision,
        event: received("01900000-0000-7000-8000-0000000000a3"),
        admitted_at: Utc::now(),
        traceparent: None,
    };
    repo.0.lock().unwrap().configurations = vec![config];
    repo.0.lock().unwrap().pending = vec![pending.clone()];
    let service = EventDispatchService::new(repo, access, executor, EmailLabelsOff);
    assert_eq!(
        dispatch(&service, pending).await.unwrap(),
        DispatchResult::Cancelled(CancellationReason::NotEnabled)
    );
}

#[tokio::test]
async fn task_date_runs_need_their_own_rollout() {
    let task_due = IncomingEvent {
        event_id: generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        payload: crate::event_trigger::EventPayload::TaskDate(
            crate::event_trigger::TaskDateArrived {
                task_id: generate_uuid_v7(),
                kind: task_date_firings_core::models::TaskDateKind::Due,
            },
        ),
    }
    .normalize()
    .unwrap();
    for (rolled_out, ran) in [(true, true), (false, false)] {
        let (repo, access, executor, mut pending) = setup();
        repo.0.lock().unwrap().configurations[0].filters =
            serde_json::from_value(json!([{"events":["task.due"]}])).unwrap();
        pending.event = task_due.clone();
        repo.0.lock().unwrap().pending[0].event = task_due.clone();
        let result = if rolled_out {
            let service = EventDispatchService::new(repo, access, executor.clone(), ROLLED_OUT);
            dispatch(&service, pending).await.unwrap()
        } else {
            let service = EventDispatchService::new(repo, access, executor.clone(), TaskDatesOff);
            dispatch(&service, pending).await.unwrap()
        };
        assert_eq!(executor.calls.lock().unwrap().len(), usize::from(ran));
        assert_eq!(
            result == DispatchResult::Cancelled(CancellationReason::NotEnabled),
            !rolled_out
        );
    }
}
