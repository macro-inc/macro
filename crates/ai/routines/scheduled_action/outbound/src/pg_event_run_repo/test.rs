use entity_kind::EntityType;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use {
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::ViewAccessLevel,
};

use super::*;
use scheduled_action_core::event_runs::EventExecutionResult;
use scheduled_action_core::models::ActionExecutionRecord;

const USER: &str = "macro|event-run@macro.com";

fn page(size: u16) -> PageSize {
    size.try_into().unwrap()
}

fn new_event(entity_id: Uuid) -> EventReference {
    serde_json::from_value(json!({
        "event_id": generate_uuid_v7(),
        "event_name": "document.updated",
        "entity_id": entity_id,
        "message_id": null,
    }))
    .unwrap()
}

async fn action(pool: &PgPool, filters: Value) -> Uuid {
    let id = generate_uuid_v7();
    action_with_id(pool, id, filters).await;
    id
}

async fn action_with_id(pool: &PgPool, id: Uuid, filters: Value) {
    let user_id = generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2) ON CONFLICT DO NOTHING",
        user_id,
        USER,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id)
           SELECT $1, $1, id FROM macro_user WHERE email = $1 ON CONFLICT DO NOTHING"#,
        USER,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO scheduled_action
            (id, owner, name, kind, task, enabled, trigger_type, event_filters, event_activated_at)
        VALUES ($1, $2, 'event run test', 'Agent', '{}', true, 'events', $3, $4)
        ON CONFLICT DO NOTHING
        "#,
        id,
        USER,
        filters,
        Utc::now() - chrono::Duration::days(1),
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn setup(pool: &PgPool) -> (PgEventRunRepo, Uuid, EventReference) {
    let id = action(pool, json!([{"events": ["document.updated"]}])).await;
    (
        PgEventRunRepo::new(pool.clone()),
        id,
        new_event(generate_uuid_v7()),
    )
}

async fn admit(repo: &PgEventRunRepo, action_id: Uuid, event: &EventReference) {
    assert_eq!(
        repo.admit(action_id, ConfigurationRevision::INITIAL, event, None)
            .await
            .unwrap(),
        AdmissionResult::Admitted,
    );
}

fn authorized(pending: PendingEventRun) -> AuthorizedEventRun {
    let access = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
        MacroUserIdStr::parse_from_str(USER).unwrap(),
        &pending.event.entity_id().unwrap().to_string(),
        EntityType::Document,
    );
    AuthorizedEventRun {
        pending,
        access: scheduled_action_core::event_runs::EventAccessCapability::Document(access),
    }
}

async fn claim(repo: &PgEventRunRepo, pending: PendingEventRun) -> Option<ClaimedEventRun> {
    let now = Utc::now();
    repo.claim(
        authorized(pending),
        ClaimToken::generate(),
        now,
        now + MAX_ACTION_TIME,
    )
    .await
    .unwrap()
}

fn completion(run: &ClaimedEventRun, outcome: EventRunOutcome) -> FinalizeEventRun {
    FinalizeEventRun {
        key: run.run.pending.key(),
        token: run.token,
        finished_at: Utc::now(),
        execution: EventExecutionResult {
            outcome,
            record: Some(ActionExecutionRecord {
                id: None,
                action_id: run.run.pending.action_id,
                resource_id: Some("run-chat".into()),
                start_time: run.started_at,
                end_time: Utc::now(),
                is_success: matches!(outcome, EventRunOutcome::Succeeded),
                result: json!({}),
                created_at: Utc::now(),
            }),
        },
    }
}

async fn state(pool: &PgPool, key: EventRunKey) -> (String, Option<Value>, Option<Uuid>) {
    let row = sqlx::query!(
        "SELECT state, outcome, execution_record_id FROM scheduled_action_event_run WHERE action_id = $1 AND event_id = $2",
        key.action_id,
        key.event_id.as_uuid(),
    )
    .fetch_one(pool)
    .await
    .unwrap();
    (row.state, row.outcome, row.execution_record_id)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_duplicate_admission_and_cascade_cleanup(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    let (a, b) = tokio::join!(
        repo.admit(id, ConfigurationRevision::INITIAL, &event, None),
        repo.admit(id, ConfigurationRevision::INITIAL, &event, None),
    );
    let results = [a.unwrap(), b.unwrap()];
    assert!(results.contains(&AdmissionResult::Admitted));
    assert!(results.contains(&AdmissionResult::AlreadyPresent));
    let pending = repo.pending_runs(page(100)).await.unwrap();
    assert_eq!(pending.len(), 1);
    let started = claim(&repo, pending[0].clone()).await.unwrap();
    repo.finalize(completion(&started, EventRunOutcome::Succeeded))
        .await
        .unwrap();
    assert_eq!(
        repo.admit(id, ConfigurationRevision::INITIAL, &event, None)
            .await
            .unwrap(),
        AdmissionResult::AlreadyPresent
    );
    sqlx::query!("DELETE FROM scheduled_action WHERE id = $1", id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM scheduled_action_event_run")
            .fetch_one(&pool)
            .await
            .unwrap(),
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM action_execution_record")
            .fetch_one(&pool)
            .await
            .unwrap(),
        Some(0)
    );
    assert_eq!(
        repo.admit(id, ConfigurationRevision::INITIAL, &event, None)
            .await
            .unwrap(),
        AdmissionResult::Ineligible
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn candidates_exact_recheck_activation_and_keyset_pages(pool: PgPool) {
    let entity_id = generate_uuid_v7();
    let event = new_event(entity_id);
    // Containment matches the name, but an ID from a different filter cannot
    // satisfy that filter. Empty IDs must not turn into unrestricted selectors.
    action(
        &pool,
        json!([
            {"events": ["document.updated"], "ids": [generate_uuid_v7()]},
            {"events": ["document.created"], "ids": [entity_id]},
        ]),
    )
    .await;
    action(&pool, json!([{"events": ["document.updated"], "ids": []}])).await;
    let null_ids = action(
        &pool,
        json!([{"events": ["document.updated"], "ids": null}]),
    )
    .await;
    let exact = action(
        &pool,
        json!([
            {"events": ["document.updated"], "ids": [entity_id]},
            {"events": ["document.updated"]},
        ]),
    )
    .await;
    let repo = PgEventRunRepo::new(pool.clone());
    let first = repo.candidate_actions(&event, None, page(1)).await.unwrap();
    let second = repo
        .candidate_actions(&event, first.next_after, page(1))
        .await
        .unwrap();
    // Pages follow action id order, and v7 ids minted in the same millisecond
    // need not sort in creation order.
    let mut expected = [null_ids, exact];
    expected.sort();
    assert_eq!(
        [
            first.configurations[0].action_id,
            second.configurations[0].action_id
        ],
        expected
    );
    assert!(
        repo.candidate_actions(&event, Some(expected[1]), page(1))
            .await
            .unwrap()
            .next_after
            .is_none()
    );
    admit(&repo, exact, &event).await;
    assert_eq!(repo.pending_runs(page(100)).await.unwrap().len(), 1);
    sqlx::query!(
        "UPDATE scheduled_action SET event_activated_at = $2 WHERE id = $1",
        null_ids,
        Utc::now() + chrono::Duration::days(1)
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.admit(null_ids, ConfigurationRevision::INITIAL, &event, None)
            .await
            .unwrap(),
        AdmissionResult::Ineligible
    );
    assert_eq!(
        repo.candidate_actions(&event, None, page(100))
            .await
            .unwrap()
            .configurations
            .len(),
        1
    );
}

struct AllowAccess;

impl scheduled_action_core::event_runs::CurrentOwnerAccess for AllowAccess {
    async fn authorize(
        &self,
        owner: &MacroUserIdStr<'static>,
        event: &EventReference,
    ) -> Result<Option<scheduled_action_core::event_runs::EventAccessCapability>, Report> {
        Ok(Some(
            scheduled_action_core::event_runs::EventAccessCapability::Document(
                EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
                    owner.clone(),
                    &event.entity_id().unwrap().to_string(),
                    EntityType::Document,
                ),
            ),
        ))
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admission_skips_invalid_first_and_middle_pages_without_truncating_fanout(pool: PgPool) {
    use scheduled_action_core::event_runs::{
        EventIngestion, EventIngestionResult, admission::EventAdmissionService,
    };
    use scheduled_action_core::event_trigger::{EventPayload, IncomingEvent};
    use std::sync::Arc;

    // Candidate pages follow action id order, and v7 ids minted in the same
    // millisecond need not sort in creation order, so mint them first and
    // hand them out sorted to fix the page layout below.
    let mut ids: [Uuid; 7] = std::array::from_fn(|_| generate_uuid_v7());
    ids.sort();
    let [
        malformed_owner,
        too_many_events,
        first_valid,
        second_valid,
        too_many_ids,
        unknown_event,
        last_valid,
    ] = ids;
    let valid = json!([{"events": ["document.updated"]}]);
    action_with_id(&pool, malformed_owner, valid.clone()).await;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id)
           SELECT $1, $1, id FROM macro_user WHERE email = $2"#,
        "invalid private owner",
        USER,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE scheduled_action SET owner = $2 WHERE id = $1",
        malformed_owner,
        "invalid private owner"
    )
    .execute(&pool)
    .await
    .unwrap();
    action_with_id(&pool, too_many_events, json!([{"events": vec!["document.updated"; scheduled_action_core::event_trigger::MAX_EVENTS_PER_FILTER + 1]}])).await;
    action_with_id(&pool, first_valid, valid.clone()).await;
    action_with_id(&pool, second_valid, valid.clone()).await;
    // Another entirely invalid page after valid candidates have been admitted.
    action_with_id(&pool, too_many_ids, json!([{"events": ["document.updated"], "ids": vec![generate_uuid_v7().to_string(); 101]}, {"events": ["document.updated"]}])).await;
    action_with_id(
        &pool,
        unknown_event,
        json!([{"events": ["document.updated", "unknown.event"]}]),
    )
    .await;
    action_with_id(&pool, last_valid, valid).await;
    let incoming = IncomingEvent {
        event_id: generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: EventPayload::Document(
            serde_json::from_value(json!({
                "event_type": "document.updated", "metadata": {
                    "document_id": generate_uuid_v7(), "owner": USER,
                    "actor_user_id": USER, "share_permission_updated": false,
                }
            }))
            .unwrap(),
        ),
    };
    let repo = Arc::new(PgEventRunRepo::new(pool.clone()));
    let first = repo
        .candidate_actions(&incoming.normalize().unwrap(), None, page(2))
        .await
        .unwrap();
    assert!(first.configurations.is_empty());
    assert_eq!(first.next_after, Some(too_many_events));
    let service = EventAdmissionService::new(
        repo.clone(),
        Arc::new(AllowAccess),
        Arc::new(crate::pg_inbox_delegates::PgInboxDelegates::new(
            pool.clone(),
        )),
        page(2),
    );
    assert_eq!(
        service.ingest(&incoming).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 3 }
    );
    let mut admitted: Vec<_> = repo
        .pending_runs(page(100))
        .await
        .unwrap()
        .into_iter()
        .map(|run| run.action_id)
        .collect();
    admitted.sort();
    assert_eq!(admitted, vec![first_valid, second_valid, last_valid]);
    assert_eq!(
        service.ingest(&incoming).await.unwrap(),
        EventIngestionResult::Admitted { inserted: 0 }
    );
    // A repository outage is not a malformed configuration and must defer intake.
    pool.close().await;
    assert!(service.ingest(&incoming).await.is_err());
}

#[test]
fn invalid_configuration_classifications_do_not_include_persisted_content() {
    fn row() -> ConfigurationRow {
        ConfigurationRow {
            parent_id: None,
            action_id: generate_uuid_v7(),
            owner: USER.into(),
            enabled: true,
            configuration_revision: 1,
            event_filters: json!([{"events": ["document.updated"]}]),
            event_activated_at: Utc::now(),
            automated_runs: None,
        }
    }
    let mut owner = row();
    owner.owner = "private malformed owner".into();
    assert_eq!(
        EventActionConfiguration::try_from(owner)
            .unwrap_err()
            .to_string(),
        "invalid_owner"
    );
    let mut revision = row();
    revision.configuration_revision = 0;
    assert_eq!(
        EventActionConfiguration::try_from(revision)
            .unwrap_err()
            .to_string(),
        "invalid_revision"
    );
    let mut filters = row();
    filters.event_filters = json!([{"events": ["private malformed event"]}]);
    assert_eq!(
        EventActionConfiguration::try_from(filters)
            .unwrap_err()
            .to_string(),
        "invalid_filters"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_workers_fifo_and_independent_actions(pool: PgPool) {
    let (repo, id, earlier_event) = setup(&pool).await;
    let later_event = new_event(earlier_event.entity_id().unwrap());
    // Admission order, deliberately opposite publication order.
    admit(&repo, id, &later_event).await;
    admit(&repo, id, &earlier_event).await;
    let other_id = action(&pool, json!([{"events": ["document.updated"]}])).await;
    admit(&repo, other_id, &earlier_event).await;
    let pending = repo.pending_runs(page(100)).await.unwrap();
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].event, later_event);
    let mut not_head = pending[0].clone();
    not_head.event = earlier_event.clone();
    assert!(claim(&repo, not_head).await.is_none());
    let (a, b) = tokio::join!(
        claim(&repo, pending[0].clone()),
        claim(&repo, pending[0].clone())
    );
    assert_eq!(usize::from(a.is_some()) + usize::from(b.is_some()), 1);
    let started = a.or(b).unwrap();
    let remaining = repo.pending_runs(page(1)).await.unwrap();
    assert_eq!(remaining[0].action_id, other_id);
    assert!(claim(&repo, remaining[0].clone()).await.is_some());
    repo.finalize(completion(&started, EventRunOutcome::Failed))
        .await
        .unwrap();
    let next = repo.pending_runs(page(1)).await.unwrap();
    assert_eq!(next[0].event, earlier_event);
    assert!(claim(&repo, next[0].clone()).await.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn manual_claim_blocks_events_and_foreign_tokens_cannot_finalize(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    // Deployed writers only set claimed; fenced manual writers set both.
    sqlx::query!(
        "UPDATE scheduled_action SET claimed = now() WHERE id = $1",
        id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.pending_runs(page(1)).await.unwrap().is_empty());
    assert!(claim(&repo, pending.clone()).await.is_none());
    sqlx::query!(
        "UPDATE scheduled_action SET claimed = NULL WHERE id = $1",
        id
    )
    .execute(&pool)
    .await
    .unwrap();
    let started = claim(&repo, pending).await.unwrap();
    let mut foreign = completion(&started, EventRunOutcome::Succeeded);
    foreign.token = ClaimToken::generate();
    assert_eq!(
        repo.finalize(foreign).await.unwrap(),
        FinalizationResult::StaleClaim
    );
    assert_eq!(state(&pool, started.run.pending.key()).await.0, "started");
    assert_eq!(
        repo.finalize(completion(&started, EventRunOutcome::Succeeded))
            .await
            .unwrap(),
        FinalizationResult::Finalized
    );
    let finished = state(&pool, started.run.pending.key()).await;
    assert!(finished.2.is_some());
    assert_eq!(
        repo.finalize(completion(&started, EventRunOutcome::Failed))
            .await
            .unwrap(),
        FinalizationResult::AlreadyFinalized
    );
    assert_eq!(state(&pool, started.run.pending.key()).await, finished);
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM action_execution_record")
            .fetch_one(&pool)
            .await
            .unwrap(),
        Some(1)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn expired_started_is_interrupted_and_never_requeued(pool: PgPool) {
    let (repo, id, first) = setup(&pool).await;
    let second = new_event(first.entity_id().unwrap());
    admit(&repo, id, &first).await;
    admit(&repo, id, &second).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let started = claim(&repo, pending).await.unwrap();
    assert_eq!(repo.reconcile(started.deadline, page(1)).await.unwrap(), 1);
    assert_eq!(repo.reconcile(started.deadline, page(1)).await.unwrap(), 0);
    assert_eq!(
        state(&pool, started.run.pending.key()).await.1,
        Some(json!({"type": "interrupted"}))
    );
    let pending = repo.pending_runs(page(1)).await.unwrap();
    assert_eq!(pending[0].event, second);
    let newer = claim(&repo, pending[0].clone()).await.unwrap();
    assert_eq!(
        repo.finalize(completion(&started, EventRunOutcome::Succeeded))
            .await
            .unwrap(),
        FinalizationResult::AlreadyFinalized
    );
    let token = sqlx::query_scalar!("SELECT claim_token FROM scheduled_action WHERE id = $1", id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(token, Some(newer.token.as_uuid()));
    assert_eq!(
        repo.admit(id, ConfigurationRevision::INITIAL, &first, None)
            .await
            .unwrap(),
        AdmissionResult::AlreadyPresent
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reconcile_does_not_release_a_replaced_token(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let started = claim(&repo, pending).await.unwrap();
    let replacement = ClaimToken::generate();
    sqlx::query!(
        "UPDATE scheduled_action SET claim_token = $2 WHERE id = $1",
        id,
        replacement.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.finalize(completion(&started, EventRunOutcome::Succeeded))
            .await
            .unwrap(),
        FinalizationResult::StaleClaim
    );
    assert_eq!(repo.reconcile(started.deadline, page(1)).await.unwrap(), 1);
    assert_eq!(
        sqlx::query_scalar!("SELECT claim_token FROM scheduled_action WHERE id = $1", id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        Some(replacement.as_uuid())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn cancellation_claim_race_has_one_terminal_direction(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let key = pending.key();
    let (started, cancelled) = tokio::join!(
        claim(&repo, pending),
        repo.cancel_pending(
            key,
            ConfigurationRevision::INITIAL,
            CancellationReason::AccessDenied
        ),
    );
    cancelled.unwrap();
    let stored = state(&pool, key).await;
    if started.is_some() {
        assert_eq!(stored.0, "started");
        assert!(stored.1.is_none());
    } else {
        assert_eq!(stored.0, "finished");
        assert_eq!(
            stored.1,
            Some(json!({"type": "cancelled", "reason": "access_denied"}))
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn revision_disable_and_cancellation_rechecks(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    repo.cancel_pending(
        pending.key(),
        ConfigurationRevision::INITIAL.next().unwrap(),
        CancellationReason::Disabled,
    )
    .await
    .unwrap();
    assert_eq!(state(&pool, pending.key()).await.0, "pending");
    sqlx::query!("UPDATE scheduled_action SET configuration_revision = configuration_revision + 1 WHERE id = $1", id).execute(&pool).await.unwrap();
    assert!(claim(&repo, pending.clone()).await.is_none());
    assert_eq!(
        repo.admit(id, ConfigurationRevision::INITIAL, &event, None)
            .await
            .unwrap(),
        AdmissionResult::Ineligible
    );
    assert_eq!(repo.reconcile(Utc::now(), page(1)).await.unwrap(), 1);
    assert_eq!(
        state(&pool, pending.key()).await.1,
        Some(json!({"type": "cancelled", "reason": "superseded"}))
    );
    let next_event = new_event(event.entity_id().unwrap());
    assert_eq!(
        repo.admit(
            id,
            ConfigurationRevision::INITIAL.next().unwrap(),
            &next_event,
            None
        )
        .await
        .unwrap(),
        AdmissionResult::Admitted
    );
    let next = repo.pending_runs(page(1)).await.unwrap().remove(0);
    sqlx::query!(
        "UPDATE scheduled_action SET enabled = false WHERE id = $1",
        id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(claim(&repo, next.clone()).await.is_none());
    assert_eq!(repo.reconcile(Utc::now(), page(1)).await.unwrap(), 1);
    assert_eq!(
        state(&pool, next.key()).await.1,
        Some(json!({"type": "cancelled", "reason": "disabled"}))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rejected_claims_release_locks_for_immediate_retry(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);

    for _ in 0..16 {
        // Reserve another connection first so checking the lock cannot implicitly
        // flush a queued rollback by reusing the claim's connection.
        let mut observer = pool.begin().await.unwrap();
        let mut stale = pending.clone();
        stale.event = new_event(event.entity_id().unwrap());
        assert!(claim(&repo, stale).await.is_none());
        assert!(lock_action(&mut observer, id).await.unwrap());
        observer.rollback().await.unwrap();
    }

    repo.cancel_pending(
        pending.key(),
        pending.revision,
        CancellationReason::AccessDenied,
    )
    .await
    .unwrap();
    // The no-pending-head rejection must release the action lock as well.
    let mut observer = pool.begin().await.unwrap();
    assert!(claim(&repo, pending).await.is_none());
    assert!(lock_action(&mut observer, id).await.unwrap());
    observer.rollback().await.unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn locked_actions_do_not_block_independent_dispatch(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let other = action(&pool, json!([{"events": ["document.updated"]}])).await;
    admit(&repo, other, &event).await;
    let pending = repo.pending_runs(page(100)).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(lock_action(&mut tx, id).await.unwrap());
    let available = repo.pending_runs(page(1)).await.unwrap();
    assert_eq!(available[0].action_id, other);
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        claim(&repo, pending[0].clone()),
    )
    .await
    .unwrap();
    assert!(result.is_none());
    assert!(claim(&repo, pending[1].clone()).await.is_some());
    tx.rollback().await.unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn failed_bookkeeping_rolls_back_history_and_claim(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let started = claim(&repo, pending).await.unwrap();
    let mut invalid = completion(&started, EventRunOutcome::Succeeded);
    invalid.execution.record.as_mut().unwrap().action_id = generate_uuid_v7();
    assert!(repo.finalize(invalid).await.is_err());
    assert_eq!(state(&pool, started.run.pending.key()).await.0, "started");
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM action_execution_record")
            .fetch_one(&pool)
            .await
            .unwrap(),
        Some(0)
    );
    let (a, b) = tokio::join!(
        repo.finalize(completion(&started, EventRunOutcome::Succeeded)),
        repo.finalize(completion(&started, EventRunOutcome::Succeeded)),
    );
    let results = [a.unwrap(), b.unwrap()];
    assert!(results.contains(&FinalizationResult::Finalized));
    assert!(results.contains(&FinalizationResult::AlreadyFinalized));
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM action_execution_record")
            .fetch_one(&pool)
            .await
            .unwrap(),
        Some(1)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn expired_manual_claim_can_be_replaced_without_stale_release(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let manual_token = ClaimToken::generate();
    sqlx::query!(
        "UPDATE scheduled_action SET claimed = $2, claim_token = $3 WHERE id = $1",
        id,
        Utc::now() - MAX_ACTION_TIME - chrono::Duration::seconds(1),
        manual_token.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let started = claim(&repo, pending).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    release_claim(&mut tx, id, manual_token.as_uuid())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        sqlx::query_scalar!("SELECT claim_token FROM scheduled_action WHERE id = $1", id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        Some(started.token.as_uuid())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admission_waits_for_configuration_lock_and_rechecks_disable(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::query!(
        "UPDATE scheduled_action SET enabled = false WHERE id = $1",
        id
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let admitting_repo = repo.clone();
    let mut admitting = tokio::spawn(async move {
        admitting_repo
            .admit(id, ConfigurationRevision::INITIAL, &event, None)
            .await
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(100), &mut admitting)
            .await
            .is_err()
    );
    tx.commit().await.unwrap();
    assert_eq!(
        admitting.await.unwrap().unwrap(),
        AdmissionResult::Ineligible
    );
    assert!(repo.pending_runs(page(1)).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reconcile_is_bounded_and_stale_configuration_does_not_cancel_started(pool: PgPool) {
    let (repo, id, first) = setup(&pool).await;
    let second = new_event(first.entity_id().unwrap());
    let third = new_event(first.entity_id().unwrap());
    admit(&repo, id, &first).await;
    admit(&repo, id, &second).await;
    admit(&repo, id, &third).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let started = claim(&repo, pending).await.unwrap();
    sqlx::query!(
        "UPDATE scheduled_action SET enabled = false WHERE id = $1",
        id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(repo.reconcile(Utc::now(), page(1)).await.unwrap(), 1);
    assert_eq!(repo.reconcile(Utc::now(), page(1)).await.unwrap(), 1);
    assert_eq!(repo.reconcile(Utc::now(), page(1)).await.unwrap(), 0);
    assert_eq!(state(&pool, started.run.pending.key()).await.0, "started");
    assert_eq!(
        repo.finalize(completion(&started, EventRunOutcome::Succeeded))
            .await
            .unwrap(),
        FinalizationResult::Finalized
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn invalid_deadlines_leave_the_run_pending(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let now = Utc::now();
    for (start, deadline) in [
        (now, now),
        (now, now + MAX_ACTION_TIME + chrono::Duration::seconds(1)),
        (now - MAX_ACTION_TIME, now - chrono::Duration::seconds(1)),
    ] {
        assert!(
            repo.claim(
                authorized(pending.clone()),
                ClaimToken::generate(),
                start,
                deadline
            )
            .await
            .is_err()
        );
    }
    assert_eq!(state(&pool, pending.key()).await.0, "pending");
    let configuration = repo.current_configuration(id).await.unwrap().unwrap();
    assert_eq!(configuration.action_id, id);
    assert_eq!(configuration.revision, pending.revision);
    assert!(
        configuration
            .filters
            .matches(&event, configuration.activated_at)
    );
    assert!(
        repo.current_configuration(generate_uuid_v7())
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delayed_bookkeeping_can_finish_before_reconciliation(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let started = claim(&repo, pending).await.unwrap();
    // Simulate persistence becoming available after the execution deadline.
    sqlx::query!(
        r#"
        UPDATE scheduled_action_event_run SET started_at = $3, deadline = $4
        WHERE action_id = $1 AND event_id = $2
        "#,
        id,
        event.event_id().as_uuid(),
        Utc::now() - MAX_ACTION_TIME,
        Utc::now() - chrono::Duration::seconds(1),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.finalize(completion(&started, EventRunOutcome::Failed))
            .await
            .unwrap(),
        FinalizationResult::Finalized
    );
    assert_eq!(repo.reconcile(Utc::now(), page(1)).await.unwrap(), 0);
    let finished = state(&pool, started.run.pending.key()).await;
    assert_eq!(finished.1, Some(json!({"type": "failed"})));
    assert!(finished.2.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_mixed_routine_admits_events_without_consuming_its_schedule(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    let filters = json!([{"events":["document.updated"]}]);
    let config = json!({"type":"multiple", "triggers":[
        {"type":"cron", "schedule":"0 0 9 * * *", "timezone":"UTC"},
        {"type":"events", "filters":filters}
    ]});
    let next = Utc::now() + chrono::Duration::hours(3);
    sqlx::query!("UPDATE scheduled_action SET trigger_type = 'multiple', trigger_config = $2, next_run_at = $3 WHERE id = $1", id, config, next).execute(&pool).await.unwrap();
    let candidates = repo
        .candidate_actions(&event, None, page(10))
        .await
        .unwrap();
    assert_eq!(candidates.configurations.len(), 1);
    admit(&repo, id, &event).await;
    assert!(repo.current_configuration(id).await.unwrap().is_some());
    // Reconciliation must retain queued events for a mixed trigger too.
    repo.reconcile(Utc::now(), page(10)).await.unwrap();
    assert_eq!(repo.pending_runs(page(10)).await.unwrap().len(), 1);
    let actual = sqlx::query_scalar!("SELECT next_run_at FROM scheduled_action WHERE id = $1", id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(actual.unwrap().timestamp_micros(), next.timestamp_micros());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn property_changes_match_general_selectors_without_duplicate_runs(pool: PgPool) {
    let entity_id = generate_uuid_v7();
    let general = action(
        &pool,
        json!([{"events":["task.property_changed"], "ids":[entity_id]}]),
    )
    .await;
    let both = action(
        &pool,
        json!([{"events":["task.status_changed", "task.property_changed"]}]),
    )
    .await;
    let other_task = action(
        &pool,
        json!([{"events":["task.property_changed"], "ids":[generate_uuid_v7()]}]),
    )
    .await;
    let priority = action(&pool, json!([{"events":["task.priority_changed"]}])).await;
    let repo = PgEventRunRepo::new(pool);
    let event: EventReference = serde_json::from_value(json!({
        "event_id":generate_uuid_v7(), "event_name":"task.status_changed", "entity_id":entity_id
    }))
    .unwrap();
    let candidates = repo
        .candidate_actions(&event, None, page(100))
        .await
        .unwrap();
    let mut ids: Vec<_> = candidates
        .configurations
        .into_iter()
        .map(|c| c.action_id)
        .collect();
    ids.sort();
    let mut expected = vec![general, both];
    expected.sort();
    assert_eq!(ids, expected);
    for action_id in expected {
        assert_eq!(
            repo.admit(action_id, ConfigurationRevision::INITIAL, &event, None)
                .await
                .unwrap(),
            AdmissionResult::Admitted
        );
        assert_eq!(
            repo.admit(action_id, ConfigurationRevision::INITIAL, &event, None)
                .await
                .unwrap(),
            AdmissionResult::AlreadyPresent
        );
    }
    for action_id in [other_task, priority] {
        assert_eq!(
            repo.admit(action_id, ConfigurationRevision::INITIAL, &event, None)
                .await
                .unwrap(),
            AdmissionResult::Ineligible
        );
    }
    assert_eq!(repo.pending_runs(page(100)).await.unwrap().len(), 2);
}

fn skipped_record(action_id: Uuid) -> ActionExecutionRecord {
    ActionExecutionRecord::skipped(
        action_id,
        Utc::now(),
        scheduled_action_core::models::ConditionResult::NotMet { probability: 0.25 },
    )
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn skipping_finishes_pending_run_and_links_its_history(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);

    repo.skip_pending(
        pending.key(),
        ConfigurationRevision::INITIAL,
        CancellationReason::ConditionNotMet,
        skipped_record(id),
    )
    .await
    .unwrap();

    let (state, outcome, record_id) = state(&pool, pending.key()).await;
    assert_eq!(state, "finished");
    assert_eq!(
        outcome,
        Some(json!({"type": "cancelled", "reason": "condition_not_met"}))
    );
    let record = sqlx::query!(
        "SELECT action_id, resource_id, is_success, result FROM action_execution_record WHERE id = $1",
        record_id.expect("skipped runs link their history"),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(record.action_id, id);
    assert_eq!(record.resource_id, None);
    assert!(record.is_success);
    assert_eq!(
        record.result["condition"],
        json!({"status": "not_met", "probability": 0.25})
    );
    assert!(repo.pending_runs(page(1)).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn skipping_leaves_started_or_superseded_runs_without_history(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let key = pending.key();

    repo.skip_pending(
        key,
        ConfigurationRevision::INITIAL.next().unwrap(),
        CancellationReason::ConditionNotMet,
        skipped_record(id),
    )
    .await
    .unwrap();
    assert_eq!(state(&pool, key).await.0, "pending");

    claim(&repo, pending).await.unwrap();
    repo.skip_pending(
        key,
        ConfigurationRevision::INITIAL,
        CancellationReason::ConditionNotMet,
        skipped_record(id),
    )
    .await
    .unwrap();

    assert_eq!(state(&pool, key).await.0, "started");
    let records = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM action_execution_record WHERE action_id = $1",
        id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(records, Some(0));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn conditions_do_not_change_candidate_matching(pool: PgPool) {
    let id = action(
        &pool,
        json!([{"events": ["document.updated"], "condition": "Is this urgent?"}]),
    )
    .await;
    let repo = PgEventRunRepo::new(pool.clone());
    let event = new_event(generate_uuid_v7());

    let page = repo
        .candidate_actions(&event, None, page(10))
        .await
        .unwrap();

    assert_eq!(
        page.configurations
            .iter()
            .map(|configuration| configuration.action_id)
            .collect::<Vec<_>>(),
        [id]
    );
    assert!(page.configurations[0].filters.has_conditions());
    admit(&repo, id, &event).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_keeps_its_change_source_and_writes_the_key_only_when_set(pool: PgPool) {
    let sourced_action = action(&pool, json!([{"events":["task.status_changed"]}])).await;
    let plain_action = action(&pool, json!([{"events":["task.status_changed"]}])).await;
    let repo = PgEventRunRepo::new(pool.clone());
    let sourced: EventReference = serde_json::from_value(json!({
        "event_id": generate_uuid_v7(),
        "event_name": "task.status_changed",
        "entity_id": generate_uuid_v7(),
        "message_id": null,
        "change_source": {
            "type": "github_pull_request",
            "url": "https://github.com/my-org/my-repo/pull/42",
            "account": { "id": "444", "login": "someone-else" },
        },
    }))
    .unwrap();
    let plain: EventReference = serde_json::from_value(json!({
        "event_id": generate_uuid_v7(),
        "event_name": "task.status_changed",
        "entity_id": generate_uuid_v7(),
        "message_id": null,
    }))
    .unwrap();

    admit(&repo, sourced_action, &sourced).await;
    admit(&repo, plain_action, &plain).await;

    let pending = repo.pending_runs(page(100)).await.unwrap();
    let run = pending
        .iter()
        .find(|run| run.action_id == sourced_action)
        .unwrap();
    assert_eq!(run.event, sourced);
    let plain_context = sqlx::query_scalar!(
        "SELECT event_context FROM scheduled_action_event_run WHERE action_id = $1",
        plain_action,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(plain_context.get("change_source").is_none());
}

fn github_event(event: &str) -> EventReference {
    serde_json::from_value(json!({
        "event_id": generate_uuid_v7(),
        "event_name": "github",
        "github": {
            "delivery_id": "d-1",
            "event": event,
            "action": "completed",
            "installation_id": 77,
            "repository": { "id": 42, "full_name": "macro-inc/macro" },
            "payload": { "workflow_run": { "conclusion": "failure" } },
        },
    }))
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn github_candidates_narrow_on_the_event_and_keep_the_payload(pool: PgPool) {
    let workflow_runs = action(
        &pool,
        json!([{"events": ["github"], "github": {"events": ["workflow_run"]}}]),
    )
    .await;
    let everything = action(&pool, json!([{"events": ["github"], "github": {}}])).await;
    action(
        &pool,
        json!([{"events": ["github"], "github": {"events": ["push"]}}]),
    )
    .await;
    action(&pool, json!([{"events": ["document.updated"]}])).await;
    let repo = PgEventRunRepo::new(pool.clone());
    let event = github_event("workflow_run");

    let candidates_page = repo
        .candidate_actions(&event, None, page(10))
        .await
        .unwrap();
    let mut candidates: Vec<_> = candidates_page
        .configurations
        .iter()
        .map(|configuration| configuration.action_id)
        .collect();
    candidates.sort();
    let mut expected = vec![workflow_runs, everything];
    expected.sort();
    assert_eq!(candidates, expected);

    admit(&repo, workflow_runs, &event).await;
    let pending = repo.pending_runs(page(10)).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].event, event);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finished_github_run_keeps_no_payload(pool: PgPool) {
    let id = action(&pool, json!([{"events": ["github"], "github": {}}])).await;
    let repo = PgEventRunRepo::new(pool.clone());
    let event = github_event("workflow_run");

    admit(&repo, id, &event).await;

    let pending = repo.pending_runs(page(10)).await.unwrap();
    assert_eq!(pending[0].event, event);

    // A finished run is only a deduplication tombstone; it keeps no payload.
    repo.cancel_pending(
        pending[0].key(),
        ConfigurationRevision::INITIAL,
        CancellationReason::Disabled,
    )
    .await
    .unwrap();
    let context = sqlx::query_scalar!(
        "SELECT event_context FROM scheduled_action_event_run WHERE action_id = $1",
        id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(context["github"].get("payload").is_none());
    assert_eq!(context["github"]["event"], "workflow_run");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_keeps_the_trace_its_event_was_admitted_in(pool: PgPool) {
    use tracing::Instrument as _;
    let _recorded = scheduled_action_core::trace_context::testing::Recorded::start();
    let (repo, traced, event) = setup(&pool).await;
    let untraced = action(&pool, json!([{"events": ["document.updated"]}])).await;
    let admission = tracing::info_span!(parent: None, "admission");
    let admitted_in = admission.in_scope(scheduled_action_core::trace_context::current);
    assert!(admitted_in.is_some());
    admit(&repo, traced, &event).instrument(admission).await;
    admit(&repo, untraced, &event).await;

    let pending = repo.pending_runs(page(100)).await.unwrap();
    let kept = |action_id| {
        pending
            .iter()
            .find(|run| run.action_id == action_id)
            .unwrap()
            .traceparent
            .clone()
    };
    assert_eq!(kept(traced), admitted_in);
    assert_eq!(kept(untraced), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_whose_record_holds_a_nul_finishes_with_it_replaced(pool: PgPool) {
    let (repo, id, event) = setup(&pool).await;
    admit(&repo, id, &event).await;
    let pending = repo.pending_runs(page(1)).await.unwrap().remove(0);
    let started = claim(&repo, pending).await.unwrap();
    let mut finished = completion(&started, EventRunOutcome::Succeeded);
    finished.execution.record.as_mut().unwrap().result =
        json!({ "type": "code", "output": { "note": "a\u{0}b", "k\u{0}": 1 } });

    assert_eq!(
        repo.finalize(finished).await.unwrap(),
        FinalizationResult::Finalized
    );
    let (state, _, record) = state(&pool, started.run.pending.key()).await;
    assert_eq!(state, "finished");
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT result FROM action_execution_record WHERE id = $1",
            record.unwrap(),
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        json!({ "type": "code", "output": { "note": "a\u{FFFD}b", "k\u{FFFD}": 1 } })
    );
}

fn event_published_at(at: DateTime<Utc>) -> EventReference {
    let millis = u128::try_from(at.timestamp_millis()).unwrap();
    let random = u128::from(generate_uuid_v7().as_u128() as u64 & 0x3fff_ffff_ffff_ffff);
    serde_json::from_value(json!({
        "event_id": Uuid::from_u128((millis << 80) | (0x7 << 76) | (0b10 << 62) | random),
        "event_name": "document.updated",
        "entity_id": generate_uuid_v7(),
        "message_id": null,
    }))
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recent_admissions_count_runs_for_events_since_a_time_up_to_a_limit(pool: PgPool) {
    let (repo, id, _) = setup(&pool).await;
    let other = action(&pool, json!([{"events": ["document.updated"]}])).await;
    let now = Utc::now();
    let window = now - chrono::Duration::hours(1);
    admit(
        &repo,
        id,
        &event_published_at(now - chrono::Duration::hours(2)),
    )
    .await;
    for _ in 0..3 {
        admit(
            &repo,
            id,
            &event_published_at(now - chrono::Duration::minutes(5)),
        )
        .await;
    }
    admit(&repo, other, &event_published_at(now)).await;
    // A finished run still counts.
    let first = repo.pending_runs(page(10)).await.unwrap();
    let mine = first.into_iter().find(|run| run.action_id == id).unwrap();
    let run = claim(&repo, mine).await.unwrap();
    repo.finalize(completion(&run, EventRunOutcome::Succeeded))
        .await
        .unwrap();

    assert_eq!(repo.recent_admissions(id, window, 10).await.unwrap(), 3);
    assert_eq!(repo.recent_admissions(id, window, 2).await.unwrap(), 2);
    assert_eq!(
        repo.recent_admissions(id, now - chrono::Duration::hours(3), 10)
            .await
            .unwrap(),
        4
    );
    assert_eq!(repo.recent_admissions(other, window, 10).await.unwrap(), 1);
}

mod cascades {
    use super::*;
    use agent_attribution::Cascade;
    use scheduled_action_core::cascade::{
        BlockReason, CascadeAdmission, CascadeLimits, CascadeVia,
    };
    use scheduled_action_core::event_runs::{BlockedTrigger, CountedAdmission};

    fn counted(parent: &Cascade, limits: CascadeLimits) -> Option<CountedAdmission> {
        Some(CountedAdmission {
            admission: CascadeAdmission::of(parent),
            limits,
        })
    }

    /// A routine A's run, the parent of the runs tests admit.
    async fn parent(pool: &PgPool) -> Cascade {
        let a = action(pool, json!([{"events": ["document.updated"]}])).await;
        Cascade::root(generate_uuid_v7(), a)
    }

    /// A run another run's change admits gets its lineage row; redelivery
    /// writes it once; the claim gives it the run's id and returns the
    /// parent, so the run continues the chain.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn an_admitted_child_is_recorded_once_and_claimed_into_its_chain(pool: PgPool) {
        let (repo, b, event) = setup(&pool).await;
        let from_a = parent(&pool).await;
        for _ in 0..2 {
            repo.admit(
                b,
                ConfigurationRevision::INITIAL,
                &event,
                counted(&from_a, CascadeLimits::DEFAULT),
            )
            .await
            .unwrap();
        }
        let rows = sqlx::query!(
            "SELECT cascade_id, parent_run_id, depth, path, via, outcome, run_id FROM scheduled_action_cascade_run WHERE action_id = $1",
            b,
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cascade_id, from_a.id);
        assert_eq!(rows[0].parent_run_id, from_a.run_id);
        assert_eq!(rows[0].depth, 1);
        assert_eq!(rows[0].path, vec![from_a.routine_id()]);
        assert_eq!(rows[0].via, "event");
        assert_eq!(rows[0].outcome, "admitted");
        assert_eq!(rows[0].run_id, None);

        let pending = repo.pending_runs(page(100)).await.unwrap().remove(0);
        let claimed = claim(&repo, pending).await.unwrap();
        assert_eq!(claimed.cascade, Some(CascadeAdmission::of(&from_a)));
        let child = claimed
            .cascade
            .unwrap()
            .child(claimed.token.as_uuid(), b)
            .unwrap();
        assert_eq!(child.id, from_a.id);
        assert_eq!(child.depth(), 1);
        let run_id = sqlx::query_scalar!(
            "SELECT run_id FROM scheduled_action_cascade_run WHERE action_id = $1",
            b
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(run_id, Some(claimed.token.as_uuid()));

        // The chain reads from either run.
        let chain = crate::pg_cascade::run_chain(&pool, b, claimed.token.as_uuid())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(chain.cascade_id, from_a.id);
        assert_eq!(chain.root_routine_id, from_a.routine_id());
        assert_eq!(chain.runs.len(), 1);
        assert_eq!(chain.runs[0].action_id, b);
        assert_eq!(chain.runs[0].blocked, None);
        let from_root = crate::pg_cascade::run_chain(&pool, from_a.routine_id(), from_a.run_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(from_root.runs, chain.runs);
        // A run id that isn't the routine's reads nothing.
        assert_eq!(
            crate::pg_cascade::run_chain(&pool, b, from_a.run_id)
                .await
                .unwrap(),
            None
        );
    }

    /// A run's change with no stamp claims into a chain of its own.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn an_unstamped_run_has_no_parent(pool: PgPool) {
        let (repo, id, event) = setup(&pool).await;
        admit(&repo, id, &event).await;
        let pending = repo.pending_runs(page(100)).await.unwrap().remove(0);
        assert_eq!(claim(&repo, pending).await.unwrap().cascade, None);
    }

    /// Fan-out and chain size are counted under the chain's lock: two
    /// concurrent admissions with one slot left admit exactly one.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn concurrent_admissions_take_the_last_slot_once(pool: PgPool) {
        let repo = PgEventRunRepo::new(pool.clone());
        let from_a = parent(&pool).await;
        let filters = json!([{"events": ["document.updated"]}]);
        let (b, c) = (
            action(&pool, filters.clone()).await,
            action(&pool, filters).await,
        );
        let limits = CascadeLimits {
            max_fan_out: 1,
            ..CascadeLimits::DEFAULT
        };
        let (to_b, to_c) = (new_event(generate_uuid_v7()), new_event(generate_uuid_v7()));
        let (first, second) = tokio::join!(
            repo.admit(
                b,
                ConfigurationRevision::INITIAL,
                &to_b,
                counted(&from_a, limits)
            ),
            repo.admit(
                c,
                ConfigurationRevision::INITIAL,
                &to_c,
                counted(&from_a, limits)
            ),
        );
        let mut results = [first.unwrap(), second.unwrap()];
        results.sort_by_key(|result| matches!(result, AdmissionResult::Blocked(_)));
        assert_eq!(
            results,
            [
                AdmissionResult::Admitted,
                AdmissionResult::Blocked(BlockReason::FanOut)
            ]
        );
        assert_eq!(repo.pending_runs(page(100)).await.unwrap().len(), 1);

        // The chain's size counts every run in it, whichever parent.
        let sized = CascadeLimits {
            max_runs: 2,
            ..CascadeLimits::DEFAULT
        };
        let d = action(&pool, json!([{"events": ["document.updated"]}])).await;
        let other_parent = from_a.child(generate_uuid_v7(), b).unwrap();
        assert_eq!(
            repo.admit(
                d,
                ConfigurationRevision::INITIAL,
                &new_event(generate_uuid_v7()),
                counted(&other_parent, sized),
            )
            .await
            .unwrap(),
            AdmissionResult::Blocked(BlockReason::CascadeSize)
        );
    }

    /// A redelivered event already admitted stays admitted at the limit, and
    /// one refused before (an hour's budget) and admitted on redelivery gets
    /// its lineage, so its run continues the chain.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn redelivery_at_the_limit_and_after_a_refusal_keeps_the_chain(pool: PgPool) {
        let (repo, b, event) = setup(&pool).await;
        let from_a = parent(&pool).await;
        let one = CascadeLimits {
            max_fan_out: 1,
            ..CascadeLimits::DEFAULT
        };
        for _ in 0..2 {
            assert_ne!(
                repo.admit(
                    b,
                    ConfigurationRevision::INITIAL,
                    &event,
                    counted(&from_a, one)
                )
                .await
                .unwrap(),
                AdmissionResult::Blocked(BlockReason::FanOut)
            );
        }

        let c = action(&pool, json!([{"events": ["document.updated"]}])).await;
        let later = new_event(generate_uuid_v7());
        repo.record_blocked(blocked(
            c,
            Some(&from_a),
            BlockReason::AutomatedBudget,
            &later,
        ))
        .await
        .unwrap();
        assert_eq!(
            repo.admit(
                c,
                ConfigurationRevision::INITIAL,
                &later,
                counted(&from_a, CascadeLimits::DEFAULT)
            )
            .await
            .unwrap(),
            AdmissionResult::Admitted
        );
        let admitted = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM scheduled_action_cascade_run WHERE action_id = $1 AND outcome = 'admitted'"#,
            c
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(admitted, 1);
    }

    fn blocked(
        action_id: Uuid,
        parent: Option<&Cascade>,
        reason: BlockReason,
        event: &EventReference,
    ) -> BlockedTrigger {
        BlockedTrigger {
            action_id,
            reason,
            parent: parent.map(CascadeAdmission::of),
            via: CascadeVia::Event,
            event: Some(event.clone()),
            limit: None,
            at: Utc::now(),
        }
    }

    async fn history(pool: &PgPool, action_id: Uuid) -> Vec<Value> {
        sqlx::query_scalar!(
            "SELECT result FROM action_execution_record WHERE action_id = $1 ORDER BY start_time",
            action_id,
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    /// Refusals for one run, routine and reason fold into one lineage row and
    /// one history record that counts them; a redelivered event counts once,
    /// even one redelivered after a newer event folded in.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn refusals_fold_and_a_redelivery_counts_once(pool: PgPool) {
        let (repo, a, _) = setup(&pool).await;
        let from_b = Cascade::root(generate_uuid_v7(), a)
            .child(generate_uuid_v7(), generate_uuid_v7())
            .unwrap();
        // UUIDv7s made in one millisecond needn't sort in order: sort them.
        let mut events = [new_event(generate_uuid_v7()), new_event(generate_uuid_v7())];
        events.sort_by_key(|event| event.event_id().as_uuid());
        let [first, second] = events;
        let mut notices = Vec::new();
        for event in [&first, &first, &second, &second, &first] {
            notices.push(
                repo.record_blocked(blocked(a, Some(&from_b), BlockReason::Cycle, event))
                    .await
                    .unwrap(),
            );
        }
        // The owner hears of the first refusal only.
        let notice = notices[0].clone().unwrap();
        assert_eq!(notice.routine_id, a);
        assert_eq!(notice.reason, BlockReason::Cycle);
        assert_eq!(notice.owner, USER);
        assert!(notices[1..].iter().all(Option::is_none));
        let rows = sqlx::query!(
            "SELECT id, outcome, blocked_count, depth, run_id FROM scheduled_action_cascade_run WHERE action_id = $1",
            a,
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].outcome, "cycle");
        assert_eq!(rows[0].blocked_count, 1);
        assert_eq!(rows[0].depth, 2);
        assert_eq!(rows[0].run_id, None);
        let records = history(&pool, a).await;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["blocked"]["reason"], "cycle");
        assert_eq!(records[0]["blocked"]["count"], 2);
        assert_eq!(records[0]["blocked"]["path"], json!(from_b.path.as_slice()));
        assert_eq!(
            records[0]["blocked"]["caused_by"],
            json!({ "routine_id": from_b.routine_id(), "run_id": from_b.run_id })
        );
        assert!(
            records[0]["error"]
                .as_str()
                .unwrap()
                .contains("already part of the chain")
        );
        let id = sqlx::query_scalar!(
            "SELECT id FROM action_execution_record WHERE action_id = $1",
            a
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(id, rows[0].id);

        // The chain, read from the refusal's record, lists it.
        let chain = crate::pg_cascade::run_chain(&pool, a, rows[0].id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(chain.cascade_id, from_b.id);
        assert_eq!(chain.runs.len(), 1);
        assert_eq!(chain.runs[0].blocked, Some(BlockReason::Cycle));
        assert_eq!(chain.runs[0].blocked_count, 1);
    }

    /// Refusals with no run fold into one record per routine per hour; a
    /// redelivered event counts once.
    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn unstamped_refusals_fold_per_hour(pool: PgPool) {
        let (repo, a, _) = setup(&pool).await;
        // UUIDv7s made in one millisecond needn't sort in order: sort them.
        let mut events = [
            new_event(generate_uuid_v7()),
            new_event(generate_uuid_v7()),
            new_event(generate_uuid_v7()),
        ];
        events.sort_by_key(|event| event.event_id().as_uuid());
        let [event, second, third] = events;
        let mut notices = Vec::new();
        for event in [&event, &event, &second, &third, &second] {
            notices.push(
                repo.record_blocked(blocked(a, None, BlockReason::AutomatedBudget, event))
                    .await
                    .unwrap(),
            );
        }
        assert!(notices[0].is_some());
        assert!(notices[1..].iter().all(Option::is_none));
        let records = history(&pool, a).await;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["blocked"]["reason"], "automated_budget");
        assert_eq!(records[0]["blocked"]["count"], 3);
        assert!(records[0]["blocked"].get("caused_by").is_none());
        let lineage = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM scheduled_action_cascade_run WHERE action_id = $1"#,
            a
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(lineage, 0);
        // Another refusal record within the day tells nobody.
        let from_c = Cascade::root(generate_uuid_v7(), generate_uuid_v7());
        assert_eq!(
            repo.record_blocked(blocked(a, Some(&from_c), BlockReason::Depth, &event))
                .await
                .unwrap(),
            None
        );
    }
}
