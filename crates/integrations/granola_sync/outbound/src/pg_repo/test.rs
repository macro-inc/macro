use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

fn connection() -> Connection {
    Connection {
        id: macro_uuid::generate_uuid_v7(),
        namespace: macro_uuid::generate_uuid_v7(),
        user_id: MacroUserIdStr::parse_from_str("macro|granola-a@test.com")
            .unwrap()
            .into_owned(),
        scope: Scope::Personal,
        enabled: false,
        endpoint_id: None,
        secret: None,
        started_at: chrono::Utc::now(),
        last_synced_at: None,
        last_error: None,
    }
}
fn event() -> Event {
    Event {
        event_id: macro_uuid::generate_uuid_v7(),
        event_type: EventType::Generated,
        note_id: NoteId("not_123456789abcde".into()),
        occurred_at: chrono::Utc::now(),
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn durable_deduplication_leases_and_stop(pool: PgPool) {
    let repo = PgSyncRepository::new(pool.clone(), &[7; 32]);
    let connection = connection();
    assert!(repo.reserve(&connection).await.unwrap());
    assert!(!repo.reserve(&connection).await.unwrap());
    assert!(
        repo.activate(
            connection.id,
            Webhook {
                id: "whe_test".into(),
                secret: SigningSecret("secret".into())
            },
            Scope::All,
        )
        .await
        .unwrap()
    );
    assert_eq!(
        repo.by_id(connection.id)
            .await
            .unwrap()
            .unwrap()
            .secret
            .unwrap()
            .0,
        "secret"
    );
    let event = event();
    repo.enqueue(connection.id, event.clone()).await.unwrap();
    repo.enqueue(connection.id, event.clone()).await.unwrap();
    let job = repo.claim().await.unwrap().unwrap();
    assert!(repo.claim().await.unwrap().is_none());
    repo.finish(&job, EventOutcome::Retry).await.unwrap();
    assert!(repo.claim().await.unwrap().is_none());
    sqlx::query!(
        "UPDATE granola_sync_events SET available_at = now() WHERE connection_id = $1",
        connection.id
    )
    .execute(&pool)
    .await
    .unwrap();
    let retry = repo.claim().await.unwrap().unwrap();
    assert_ne!(job.lease_id, retry.lease_id);
    repo.finish(&job, EventOutcome::Synced).await.unwrap(); // expired worker cannot complete a newer lease
    let state = sqlx::query!(
        "SELECT completed_at FROM granola_sync_events WHERE connection_id = $1",
        connection.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(state.completed_at.is_none());
    repo.finish(&retry, EventOutcome::Synced).await.unwrap();
    repo.enqueue(connection.id, event).await.unwrap();
    assert!(repo.claim().await.unwrap().is_none());
    repo.enqueue(connection.id, super::test::event())
        .await
        .unwrap();
    repo.stop(connection.id).await.unwrap();
    assert!(repo.claim().await.unwrap().is_none());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn a_given_up_event_is_never_claimed_again(pool: PgPool) {
    let repo = PgSyncRepository::new(pool.clone(), &[7; 32]);
    let connection = connection();
    assert!(repo.reserve(&connection).await.unwrap());
    assert!(
        repo.activate(
            connection.id,
            Webhook {
                id: "whe_test".into(),
                secret: SigningSecret("secret".into())
            },
            Scope::All,
        )
        .await
        .unwrap()
    );
    repo.enqueue(connection.id, event()).await.unwrap();
    let job = repo.claim().await.unwrap().unwrap();
    repo.finish(&job, EventOutcome::GaveUp).await.unwrap();
    // Even once its backoff would have passed, the event stays done.
    sqlx::query!(
        "UPDATE granola_sync_events SET available_at = now() WHERE connection_id = $1",
        connection.id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.claim().await.unwrap().is_none());
    let state = sqlx::query!(
        "SELECT completed_at, attempts FROM granola_sync_events WHERE connection_id = $1",
        connection.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(state.completed_at.is_some());
    assert_eq!(state.attempts, 1);
    let current = repo.by_id(connection.id).await.unwrap().unwrap();
    assert_eq!(current.last_error, Some(SyncIssue::MeetingSyncFailed));
    assert!(current.enabled);
}

#[tokio::test]
async fn encryption_is_bound_to_the_connection() {
    // No database I/O: a lazy pool suffices for the cipher round trip.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/test")
        .unwrap();
    let repo = PgSyncRepository::new(pool, &[7; 32]);
    let id = macro_uuid::generate_uuid_v7();
    let encrypted = repo.encrypt(id, SigningSecret("secret".into())).unwrap();
    assert!(
        repo.decrypt(macro_uuid::generate_uuid_v7(), encrypted)
            .is_err()
    );
}

use crate::{accounts::ConnectedAccounts, api::GranolaApi};
use granola_sync_core::service::{Service, SyncService};
use integrations_core::mcp_runtime::Connectors;
use std::sync::Arc;
use {
    call_core::imports::CallImportService, call_core::imports::ImportedCall,
    call_core::imports::ImportedCallPreview, call_core::imports::ImportedCallRecord,
    call_core::records::CallEntityRecord, call_core::records::CallProvider,
};
use {integration_catalog::fake::FakeConnection, integration_catalog::fake::FakeConnectors};
use {
    integrations_core::models::ConnectorId, integrations_core::models::ConnectorKey,
    integrations_core::service::ConnectionManagementService,
};

/// Granola's answer to every call: a webhook registered for a personal key.
const REGISTERED: &str = r#"{"id":"whe_test","signing_secret":"whsec_c2VjcmV0"}"#;

fn service(
    pool: PgPool,
    connectors: Arc<Connectors>,
) -> Service<
    PgSyncRepository,
    GranolaApi<Connectors>,
    ConnectedAccounts<Connectors>,
    crate::signature::StandardWebhooks,
> {
    Service {
        repo: PgSyncRepository::new(pool, &[7; 32]),
        granola: GranolaApi(connectors.clone()),
        accounts: ConnectedAccounts(connectors),
        verifier: crate::signature::StandardWebhooks,
        calls: Arc::new(Calls),
        backfill_rollout: Arc::new(crate::rollout::FlaggedBackfill::<
            feature_flags_core::fake::FakeFeatureFlags,
        >(None)),
        public_url: "https://macro.test".into(),
    }
}

struct Calls;
#[async_trait]
impl CallImportService for Calls {
    async fn ingest(&self, _: ImportedCall) -> Result<Uuid> {
        panic!("webhook receipt must only enqueue")
    }
    async fn list(&self, _: &MacroUserIdStr<'static>) -> Result<Vec<ImportedCallPreview>> {
        Ok(vec![])
    }
    async fn list_source_records(
        &self,
        _: &MacroUserIdStr<'static>,
        _: CallProvider,
    ) -> Result<Vec<ImportedCallRecord>> {
        Ok(vec![])
    }
    async fn read(&self, _: &MacroUserIdStr<'static>, _: Uuid) -> Result<Option<CallEntityRecord>> {
        Ok(None)
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn connecting_starts_sync_and_disconnecting_stops_it_without_leaking_deliveries(
    pool: PgPool,
) {
    use base64::Engine;
    use hmac::{Hmac, Mac};
    let user = connection().user_id;
    let fake = FakeConnectors::new().with_connection(
        &user,
        FakeConnection::app("granola").answering(http::StatusCode::OK, REGISTERED),
    );
    let connectors = Arc::new(fake.build());
    let service = service(pool, connectors.clone());
    // Connecting the account is enough; no user action starts sync.
    service.reconcile().await.unwrap();
    let connection = service.repo.by_user(&user).await.unwrap().unwrap();
    assert!(connection.enabled);
    assert_eq!(connection.scope, Scope::All);
    service.reconcile().await.unwrap();
    assert_eq!(
        service.repo.by_user(&user).await.unwrap().unwrap().id,
        connection.id,
        "an active sync is not re-registered"
    );
    let id = macro_uuid::generate_uuid_v7().to_string();
    let timestamp = chrono::Utc::now().timestamp().to_string();
    let body = serde_json::to_vec(&serde_json::json!({
        "event_id":id, "event_type":"note.generated", "note_id":"not_123456789abcde",
        "occurred_at": connection.started_at - chrono::Duration::seconds(30)
    }))
    .unwrap();
    let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(b"secret").unwrap();
    mac.update(format!("{id}.{timestamp}.").as_bytes());
    mac.update(&body);
    let signature = format!(
        "v1,{}",
        base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())
    );
    let delivery = || Delivery {
        id: &id,
        timestamp: &timestamp,
        signature: &signature,
        body: &body,
    };
    let calls_before = fake.api_calls().len();
    service.receive(connection.id, delivery()).await.unwrap();
    assert_eq!(
        fake.api_calls().len(),
        calls_before,
        "webhook receipt must only enqueue, never fetch provider content"
    );
    let job = service.repo.claim().await.unwrap().unwrap();
    assert_eq!(job.event.event_id.to_string(), id); // accepted despite provider clock skew
    service
        .repo
        .finish(&job, EventOutcome::Synced)
        .await
        .unwrap();
    let invalid = Delivery {
        signature: "v1,invalid",
        ..delivery()
    };
    assert!(matches!(
        service.receive(connection.id, invalid).await,
        Err(SyncError::InvalidDelivery)
    ));
    // Disconnecting stops sync; reconnecting restarts it with the same namespace.
    let granola = ConnectorKey::App(ConnectorId::parse("granola").unwrap());
    connectors
        .set_enabled(&user, &granola, false)
        .await
        .unwrap();
    service.reconcile().await.unwrap();
    assert!(!service.repo.by_user(&user).await.unwrap().unwrap().enabled);
    connectors.set_enabled(&user, &granola, true).await.unwrap();
    service.reconcile().await.unwrap();
    let renewed = service.repo.by_user(&user).await.unwrap().unwrap();
    assert!(renewed.enabled);
    assert_ne!(renewed.id, connection.id);
    assert_eq!(renewed.namespace, connection.namespace);
    assert!(matches!(
        service.receive(connection.id, delivery()).await,
        Err(SyncError::InvalidDelivery)
    ));
}

/// A tools-only Granola connection (the vendor's MCP server) gets no sync:
/// reconciling registers nothing and calls nothing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn a_tools_only_connection_gets_no_granola_sync(pool: PgPool) {
    let user = connection().user_id;
    let fake = FakeConnectors::new()
        .with_overlay("granola", "https://mcp.granola.ai/mcp")
        .with_connection(&user, FakeConnection::app("granola"));
    let service = service(pool, Arc::new(fake.build()));

    service.reconcile().await.unwrap();

    assert!(service.repo.by_user(&user).await.unwrap().is_none());
    assert!(fake.api_calls().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn backfill_pages_are_leased_resumed_and_restarted_on_connect(pool: PgPool) {
    let repo = PgSyncRepository::new(pool.clone(), &[7; 32]);
    let webhook = || Webhook {
        id: "whe_test".into(),
        secret: SigningSecret("secret".into()),
    };
    let connection = connection();
    assert!(repo.reserve(&connection).await.unwrap());
    // A reservation still being set up has nothing to backfill yet.
    assert!(repo.claim_backfill().await.unwrap().is_none());
    assert!(
        repo.activate(connection.id, webhook(), Scope::All)
            .await
            .unwrap()
    );

    let first = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(first.connection.id, connection.id);
    assert_eq!(first.cursor, None);
    assert_eq!(first.attempts, 1);
    assert!(repo.claim_backfill().await.unwrap().is_none());

    repo.finish_backfill(
        &first,
        BackfillStep::Next {
            cursor: "page-2".into(),
            skipped: vec![],
        },
    )
    .await
    .unwrap();
    let second = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(second.cursor.as_deref(), Some("page-2"));
    assert_eq!(second.seen_cursors, [cursor_hash("page-2")]);
    assert_eq!(second.attempts, 1);

    // An expired worker's lease cannot move the backfill.
    let error = repo
        .finish_backfill(&first, BackfillStep::Done { skipped: vec![] })
        .await
        .unwrap_err();
    assert!(
        error
            .downcast_current_context::<LostBackfillLease>()
            .is_some()
    );
    repo.finish_backfill(&second, BackfillStep::Retry)
        .await
        .unwrap();
    // A failed page waits out its backoff before it is retried.
    assert!(repo.claim_backfill().await.unwrap().is_none());
    sqlx::query!(
        "UPDATE granola_sync_connections SET backfill_available_at = now() WHERE id = $1",
        connection.id
    )
    .execute(&pool)
    .await
    .unwrap();
    let retry = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(retry.cursor.as_deref(), Some("page-2"));
    assert_eq!(retry.attempts, 2);

    // A throttled page waits briefly and does not spend its attempt.
    repo.finish_backfill(
        &retry,
        BackfillStep::Throttled(std::time::Duration::from_secs(60)),
    )
    .await
    .unwrap();
    assert!(repo.claim_backfill().await.unwrap().is_none());
    sqlx::query!(
        "UPDATE granola_sync_connections SET backfill_available_at = now() WHERE id = $1",
        connection.id
    )
    .execute(&pool)
    .await
    .unwrap();
    let retry = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(retry.cursor.as_deref(), Some("page-2"));
    assert_eq!(retry.attempts, 2);

    repo.mark_backfilled(&retry, &NoteId("not_aaaaaaaaaaaaaa".into()))
        .await
        .unwrap();
    repo.finish_backfill(&retry, BackfillStep::RestartListing)
        .await
        .unwrap();
    let from_start = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(from_start.cursor, None);
    assert!(from_start.restarted);
    assert!(from_start.seen_cursors.is_empty());
    assert_eq!(from_start.attempts, 1);
    assert!(from_start.handled.is_empty());

    repo.finish_backfill(&from_start, BackfillStep::Done { skipped: vec![] })
        .await
        .unwrap();
    assert!(repo.claim_backfill().await.unwrap().is_none());

    // Connecting Granola again starts history over on the new connection.
    let reconnected = Connection {
        id: macro_uuid::generate_uuid_v7(),
        ..connection.clone()
    };
    assert!(repo.reserve(&reconnected).await.unwrap());
    assert!(
        repo.activate(reconnected.id, webhook(), Scope::All)
            .await
            .unwrap()
    );
    let restarted = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(restarted.connection.id, reconnected.id);
    assert_eq!(restarted.cursor, None);
    assert_eq!(restarted.attempts, 1);

    // A stopped sync is not backfilled.
    repo.finish_backfill(&restarted, BackfillStep::Retry)
        .await
        .unwrap();
    repo.stop(reconnected.id).await.unwrap();
    sqlx::query!(
        "UPDATE granola_sync_connections SET backfill_available_at = now() WHERE id = $1",
        reconnected.id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.claim_backfill().await.unwrap().is_none());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn backfill_progress_losses_give_ups_and_deferrals_are_recorded(pool: PgPool) {
    let repo = PgSyncRepository::new(pool.clone(), &[7; 32]);
    let connection = connection();
    assert!(repo.reserve(&connection).await.unwrap());
    assert!(
        repo.activate(
            connection.id,
            Webhook {
                id: "whe_test".into(),
                secret: SigningSecret("secret".into()),
            },
            Scope::All,
        )
        .await
        .unwrap()
    );
    let available = |pool: PgPool| async move {
        sqlx::query!(
            "UPDATE granola_sync_connections SET backfill_available_at = now() WHERE id = $1",
            connection.id
        )
        .execute(&pool)
        .await
        .unwrap();
    };
    // Deferrals back off from ten minutes, doubling, and keep the attempt.
    let job = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(job.deferrals, 0);
    assert_deferral(&repo, &pool, &job, 600).await;
    available(pool.clone()).await;
    let job = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!((job.attempts, job.deferrals), (1, 1));
    assert_deferral(&repo, &pool, &job, 1200).await;
    available(pool.clone()).await;
    // A long streak waits at most an hour, so opting a user in takes effect
    // within an hour.
    sqlx::query!(
        "UPDATE granola_sync_connections SET backfill_deferrals = 20 WHERE id = $1",
        connection.id
    )
    .execute(&pool)
    .await
    .unwrap();
    let job = repo.claim_backfill().await.unwrap().unwrap();
    assert_deferral(&repo, &pool, &job, 3600).await;
    available(pool.clone()).await;

    // Notes handled on a page are remembered until the page moves on; a
    // stale lease cannot record one.
    let job = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(job.deferrals, 21);
    let note = NoteId("not_aaaaaaaaaaaaaa".into());
    repo.mark_backfilled(&job, &note).await.unwrap();
    repo.finish_backfill(&job, BackfillStep::Retry)
        .await
        .unwrap();
    let error = repo
        .mark_backfilled(&job, &NoteId("not_bbbbbbbbbbbbbb".into()))
        .await
        .unwrap_err();
    assert!(
        error
            .downcast_current_context::<LostBackfillLease>()
            .is_some()
    );
    available(pool.clone()).await;
    let job = repo.claim_backfill().await.unwrap().unwrap();
    assert_eq!(job.handled, vec![note]);
    // Any outcome other than a deferral ends the deferral streak.
    assert_eq!(job.deferrals, 0);

    let skipped = SkippedNote {
        note_id: NoteId("not_cccccccccccccc".into()),
        reason: SkipReason::OutOfTime,
    };
    repo.finish_backfill(
        &job,
        BackfillStep::Next {
            cursor: "page-2".into(),
            skipped: vec![skipped],
        },
    )
    .await
    .unwrap();
    let job = repo.claim_backfill().await.unwrap().unwrap();
    assert!(job.handled.is_empty());
    let lost = sqlx::query_scalar!(
        "SELECT backfill_skipped FROM granola_sync_connections WHERE id = $1",
        connection.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        lost,
        serde_json::json!([{"note_id": "not_cccccccccccccc", "reason": "out_of_time"}])
    );

    // Giving up ends the backfill and says why.
    repo.finish_backfill(&job, BackfillStep::GaveUp(GiveUpReason::RepeatedCursor))
        .await
        .unwrap();
    available(pool.clone()).await;
    assert!(repo.claim_backfill().await.unwrap().is_none());
    let gave_up = sqlx::query_scalar!(
        "SELECT backfill_gave_up FROM granola_sync_connections WHERE id = $1",
        connection.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(gave_up.as_deref(), Some("repeated_cursor"));
}

async fn assert_deferral(repo: &PgSyncRepository, pool: &PgPool, job: &BackfillJob, seconds: i64) {
    let before = sqlx::query_scalar!(r#"SELECT clock_timestamp() AS "at!""#)
        .fetch_one(pool)
        .await
        .unwrap();
    repo.finish_backfill(job, BackfillStep::Deferred)
        .await
        .unwrap();
    let after = sqlx::query_scalar!(r#"SELECT clock_timestamp() AS "at!""#)
        .fetch_one(pool)
        .await
        .unwrap();
    let available_at = sqlx::query_scalar!(
        "SELECT backfill_available_at FROM granola_sync_connections WHERE id = $1",
        job.connection.id
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let delay = chrono::Duration::seconds(seconds);
    assert!(
        (before..=after).contains(&(available_at - delay)),
        "{available_at} was outside the expected {seconds}s deferral window"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn the_skipped_note_record_keeps_only_the_newest_entries(pool: PgPool) {
    let repo = PgSyncRepository::new(pool.clone(), &[7; 32]);
    let connection = connection();
    assert!(repo.reserve(&connection).await.unwrap());
    assert!(
        repo.activate(
            connection.id,
            Webhook {
                id: "whe_test".into(),
                secret: SigningSecret("secret".into()),
            },
            Scope::All,
        )
        .await
        .unwrap()
    );
    let skipped = |from: i32, count: i32| -> Vec<SkippedNote> {
        (from..from + count)
            .map(|n| SkippedNote {
                note_id: NoteId(format!("not_{n:014}")),
                reason: SkipReason::FetchFailed,
            })
            .collect()
    };
    let page = |skipped: Vec<SkippedNote>| BackfillStep::Next {
        cursor: "next".into(),
        skipped,
    };

    let job = repo.claim_backfill().await.unwrap().unwrap();
    repo.finish_backfill(&job, page(skipped(0, BACKFILL_SKIPPED_KEPT)))
        .await
        .unwrap();
    let job = repo.claim_backfill().await.unwrap().unwrap();
    repo.finish_backfill(&job, page(skipped(BACKFILL_SKIPPED_KEPT, 5)))
        .await
        .unwrap();
    // A page with nothing skipped leaves the record as it is.
    let job = repo.claim_backfill().await.unwrap().unwrap();
    repo.finish_backfill(&job, page(vec![])).await.unwrap();

    let record = sqlx::query_scalar!(
        "SELECT backfill_skipped FROM granola_sync_connections WHERE id = $1",
        connection.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let record = record.as_array().unwrap();
    assert_eq!(record.len(), 1000);
    assert_eq!(record[0]["note_id"], "not_00000000000005");
    assert_eq!(
        record[999]["note_id"],
        format!("not_{:014}", BACKFILL_SKIPPED_KEPT + 4)
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn only_known_give_up_reasons_are_stored(pool: PgPool) {
    let repo = PgSyncRepository::new(pool.clone(), &[7; 32]);
    let connection = connection();
    assert!(repo.reserve(&connection).await.unwrap());
    let stored = sqlx::query!(
        "UPDATE granola_sync_connections SET backfill_gave_up = 'unknown' WHERE id = $1",
        connection.id
    )
    .execute(&pool)
    .await
    .unwrap_err();
    let violation = stored.as_database_error().unwrap();
    assert_eq!(violation.code().as_deref(), Some("23514"));
    assert_eq!(
        violation.constraint(),
        Some("granola_sync_connections_backfill_gave_up_check")
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("users"))
)]
async fn stopping_after_a_claim_rejects_progress_and_page_completion(pool: PgPool) {
    let repo = PgSyncRepository::new(pool, &[7; 32]);
    let connection = connection();
    assert!(repo.reserve(&connection).await.unwrap());
    assert!(
        repo.activate(
            connection.id,
            Webhook {
                id: "whe_test".into(),
                secret: SigningSecret("secret".into())
            },
            Scope::All,
        )
        .await
        .unwrap()
    );
    let job = repo.claim_backfill().await.unwrap().unwrap();
    repo.stop(connection.id).await.unwrap();
    let progress = repo
        .mark_backfilled(&job, &NoteId("not_aaaaaaaaaaaaaa".into()))
        .await;
    let finish = repo
        .finish_backfill(&job, BackfillStep::Done { skipped: vec![] })
        .await;
    assert!(progress.is_err());
    assert!(finish.is_err());
}
