//! What a message that keeps failing costs, when it stops, and what brings
//! it back.

use super::{fixture, snapshot};
use crate::mailbox_pg::PgMailboxSync;
use email_api_client_core::models::{
    Attention, EmailApiError, GateLimit, MailFolder, MailFolderCatalog, MailboxChangePage,
    MailboxMessage, MailboxState, ProviderId, RateLimitOrigin, RoundStart, StreamPosition,
    StreamToken,
};
use email_core::mailbox::claim::StreamClaim;
use email_core::mailbox::progress::MailboxProgressRepository;
use email_core::mailbox::schedule::POLL_INTERVALS;
use email_core::mailbox::*;
use email_core::telemetry_capture::Telemetry;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use uuid::Uuid;

/// Answers message reads and folder pages in order.
#[derive(Default)]
pub(super) struct Provider {
    messages: Mutex<VecDeque<Result<Option<MailboxMessage>, EmailApiError>>>,
    pages: Mutex<VecDeque<MailboxChangePage>>,
}

impl Provider {
    pub(super) fn answering(messages: Vec<Result<Option<MailboxMessage>, EmailApiError>>) -> Self {
        Self {
            messages: Mutex::new(messages.into()),
            ..Self::default()
        }
    }

    pub(super) fn paging(pages: Vec<MailboxChangePage>) -> Self {
        Self {
            pages: Mutex::new(pages.into()),
            ..Self::default()
        }
    }
}

/// Shares a double between the live and import reads; the gateway port is
/// the core's, so it is implemented on this local handle rather than `Arc`.
pub(super) struct Shared<T>(Arc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl MailboxGateway for Shared<Provider> {
    async fn folders(&self, _: MailboxKey) -> Result<MailFolderCatalog, EmailApiError> {
        Ok(MailFolderCatalog::Folders(Vec::new()))
    }
    async fn changes(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: Option<&StreamToken>,
        _: RoundStart,
    ) -> Result<MailboxChangePage, EmailApiError> {
        Ok(self.pages.lock().unwrap().pop_front().unwrap())
    }
    async fn message(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: &[MailFolder],
    ) -> Result<Option<MailboxMessage>, EmailApiError> {
        self.messages.lock().unwrap().pop_front().unwrap()
    }
    async fn admitted_requests(&self, _: MailboxKey) -> Option<u64> {
        None
    }
}

/// Live and import reads answer from the same queues.
pub(super) fn sync(
    repo: &PgMailboxSync,
    provider: Provider,
) -> MailboxSyncService<PgMailboxSync, Shared<Provider>, PgMailboxSync> {
    let provider = Shared(Arc::new(provider));
    MailboxSyncService::new(repo.clone(), provider.clone(), provider, repo.clone())
}

/// `attempts` is what the row had before its next claim adds one.
pub(super) async fn queue(db: &PgPool, link: Uuid, provider_id: &str, attempts: i32) {
    sqlx::query!(
        "INSERT INTO email_message_reconciliation (link_id,generation,provider_id,is_import,attempts) VALUES ($1,1,$2,true,$3)",
        link,
        provider_id,
        attempts
    )
    .execute(db)
    .await
    .unwrap();
}

pub(super) struct Row {
    pub(super) attempts: i32,
    pub(super) abandoned: bool,
    pub(super) delay_seconds: i64,
}

pub(super) async fn row(db: &PgPool, link: Uuid, provider_id: &str) -> Row {
    let row = sqlx::query!(
        r#"SELECT attempts,
            available_at = 'infinity' AS "abandoned!",
            CASE WHEN available_at = 'infinity' THEN 0
                ELSE ceil(EXTRACT(EPOCH FROM available_at - now()))::bigint END AS "delay_seconds!"
        FROM email_message_reconciliation WHERE link_id = $1 AND provider_id = $2"#,
        link,
        provider_id
    )
    .fetch_one(db)
    .await
    .unwrap();
    Row {
        attempts: row.attempts,
        abandoned: row.abandoned,
        delay_seconds: row.delay_seconds,
    }
}

pub(super) fn outcomes(telemetry: &Telemetry) -> Vec<(String, String, Option<String>)> {
    telemetry
        .spans("outlook.sync.reconcile")
        .into_iter()
        .map(|span| {
            (
                span["outlook.outcome"].clone(),
                span["outlook.defer_reason"].clone(),
                span.get("outlook.defer_seconds").cloned(),
            )
        })
        .collect()
}

fn permanent() -> EmailApiError {
    EmailApiError::Permanent {
        message: "invalid Microsoft Graph response: unexpected value at conversationId".into(),
    }
}

fn invitation(link: Uuid, provider_id: &str) -> MailboxMessage {
    let state = MailboxState {
        in_inbox: true,
        attention: Attention::Primary,
        ..Default::default()
    };
    MailboxMessage {
        calendar_parts_unavailable: true,
        ..snapshot(link, provider_id, state, "v1")
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_message_refused_outright_stops_after_three_attempts_until_it_changes(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "malformed", 2).await;
    let service = sync(&repo, Provider::answering(vec![Err(permanent())]));

    assert!(service.reconcile_once().await.is_err());

    let abandoned = row(&db, link, "malformed").await;
    assert!(
        abandoned.abandoned,
        "the third refusal abandons the message"
    );
    assert_eq!(abandoned.attempts, 0);
    assert!(
        repo.claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none(),
        "an abandoned message is not claimed again"
    );
    assert_eq!(
        outcomes(&telemetry),
        [("abandoned".into(), "permanent".into(), None)]
    );
    let events = telemetry.events("mailbox message abandoned");
    let [(level, fields)] = events.as_slice() else {
        panic!("expected one abandonment, got {events:?}");
    };
    assert_eq!(*level, tracing::Level::WARN);
    assert_eq!(fields["link_id"], link.to_string());
    assert_eq!(fields["attempts"], "3");
    assert_eq!(fields["defer_reason"], "permanent");

    let backlog = repo
        .backlogs()
        .await
        .unwrap()
        .into_iter()
        .find(|backlog| backlog.link_id == link)
        .unwrap();
    assert_eq!(
        (
            backlog.abandoned,
            backlog.queued,
            backlog.parked,
            backlog.parked_until_max_seconds
        ),
        (1, 0, 0, 0)
    );

    // A new change from the provider queues it again with fresh attempts.
    let stream = repo
        .claim_stream(Uuid::now_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    repo.commit_page(
        &stream,
        &MailboxChangePage {
            changed: vec![ProviderId::new("malformed").unwrap()],
            removed: Vec::new(),
            position: StreamPosition::Checkpoint(StreamToken::new("next".into())),
            reader_revision: 1,
        },
        POLL_INTERVALS,
    )
    .await
    .unwrap();
    let revived = repo
        .claim_message(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert_eq!(revived.provider_id.as_str(), "malformed");
    assert_eq!(revived.attempts, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_forbidden_message_fails_on_its_own_instead_of_asking_for_reauth(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "denied", 0).await;
    let service = sync(
        &repo,
        Provider::answering(vec![
            Err(EmailApiError::Forbidden),
            Err(EmailApiError::Forbidden),
        ]),
    );

    assert!(service.reconcile_once().await.is_err());
    sqlx::query!(
        "UPDATE email_message_reconciliation SET attempts = 2, available_at = now() WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(service.reconcile_once().await.is_err());

    assert_eq!(
        outcomes(&telemetry),
        [
            ("deferred".into(), "forbidden".into(), Some("600".into())),
            ("abandoned".into(), "forbidden".into(), None),
        ]
    );
    assert!(row(&db, link, "denied").await.abandoned);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_provider_outage_backs_a_message_off_but_never_abandons_it(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "waiting", 0).await;
    let failures = 60;
    let service = sync(
        &repo,
        Provider::answering(
            (0..failures)
                .map(|_| {
                    Err(EmailApiError::Transient {
                        message: "Microsoft Graph returned HTTP 503".into(),
                    })
                })
                .collect(),
        ),
    );

    for _ in 0..failures {
        assert!(service.reconcile_once().await.is_err());
        assert!(!row(&db, link, "waiting").await.abandoned);
        sqlx::query!(
            "UPDATE email_message_reconciliation SET available_at = now() WHERE link_id = $1",
            link
        )
        .execute(&db)
        .await
        .unwrap();
    }

    let delays: Vec<String> = outcomes(&telemetry)
        .into_iter()
        .map(|(outcome, reason, delay)| {
            assert_eq!((outcome.as_str(), reason.as_str()), ("deferred", "other"));
            delay.unwrap()
        })
        .collect();
    let expected: Vec<String> = [30, 60, 120, 240, 480, 960]
        .into_iter()
        .chain(std::iter::repeat_n(1800, failures - 6))
        .map(|seconds| seconds.to_string())
        .collect();
    assert_eq!(delays, expected);
    assert!(telemetry.events("mailbox message abandoned").is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_provider_outage_leaves_the_message_waiting_thirty_minutes(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "waiting", 49).await;
    let service = sync(
        &repo,
        Provider::answering(vec![Err(EmailApiError::Transient {
            message: "Microsoft Graph transport failed".into(),
        })]),
    );

    assert!(service.reconcile_once().await.is_err());

    let waiting = row(&db, link, "waiting").await;
    assert_eq!((waiting.abandoned, waiting.attempts), (false, 49));
    assert!(
        (1799..=1800).contains(&waiting.delay_seconds),
        "it waits the longest backoff, got {}",
        waiting.delay_seconds
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_message_that_keeps_failing_for_a_reason_of_its_own_stops_after_a_day(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "conflicted", 49).await;
    let service = sync(
        &repo,
        Provider::answering(vec![Err(EmailApiError::Conflict)]),
    );

    assert!(service.reconcile_once().await.is_err());

    assert!(row(&db, link, "conflicted").await.abandoned);
    assert_eq!(
        outcomes(&telemetry),
        [("abandoned".into(), "other".into(), None)]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mailbox_wide_refusals_do_not_bring_a_message_closer_to_abandonment(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "throttled", 49).await;
    let service = sync(
        &repo,
        Provider::answering(vec![Err(EmailApiError::RateLimited {
            retry_after: Some(Duration::from_secs(12)),
            origin: RateLimitOrigin::Gate(GateLimit::Window),
        })]),
    );

    assert!(service.reconcile_once().await.is_err());

    let throttled = row(&db, link, "throttled").await;
    assert_eq!((throttled.abandoned, throttled.attempts), (false, 49));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn new_mail_on_a_message_an_import_was_reading_waits_for_no_import_delay(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "both", 0).await;
    let import = repo
        .claim_message(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert!(import.is_import);
    // While the import reads it, a synced folder's page lists the message.
    sqlx::query!(
        "UPDATE email_sync_streams SET initial_complete = true, position = 'checkpoint' WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let stream = repo
        .claim_stream(Uuid::now_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    repo.commit_page(
        &stream,
        &MailboxChangePage {
            changed: vec![ProviderId::new("both").unwrap()],
            removed: Vec::new(),
            position: StreamPosition::Checkpoint(StreamToken::new("next".into())),
            reader_revision: 1,
        },
        POLL_INTERVALS,
    )
    .await
    .unwrap();

    // The import's share of the request window refuses the read; live
    // reads still have room.
    repo.release_message(
        &import,
        MessageRetry::After {
            seconds: 590,
            counted: false,
        },
    )
    .await
    .unwrap();

    assert!(row(&db, link, "both").await.delay_seconds <= 0);
    let live = repo
        .claim_message(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert!(!live.is_import);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_abandoned_import_message_does_not_hold_the_import_open(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = fixture(&db).await;
    sqlx::query!(
        "UPDATE email_sync_streams SET initial_complete = true, attachments_rechecked = true WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete,next_run_at) VALUES ($1,$2,1,'folder_catalog','mail',true,now() + interval '1 hour')",
        Uuid::now_v7(),
        link
    )
    .execute(&db)
    .await
    .unwrap();
    queue(&db, link, "malformed", 2).await;
    let provider = Provider::answering(vec![Err(permanent())]);
    provider.pages.lock().unwrap().push_back(MailboxChangePage {
        changed: Vec::new(),
        removed: Vec::new(),
        position: StreamPosition::Checkpoint(StreamToken::new("next".into())),
        reader_revision: 1,
    });
    let service = sync(&repo, provider);

    assert!(service.reconcile_once().await.is_err());
    // The folder's next delta poll settles the import.
    assert!(service.enumerate_once().await.unwrap());

    assert_eq!(telemetry.events("outlook import completed").len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_invitation_waits_for_its_calendar_parts_then_imports_without_them(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "invite", 0).await;
    let service = sync(
        &repo,
        Provider::answering(vec![
            Ok(Some(invitation(link, "invite"))),
            Ok(Some(invitation(link, "invite"))),
        ]),
    );

    assert!(service.reconcile_once().await.is_err());
    sqlx::query!(
        "UPDATE email_message_reconciliation SET attempts = 2, available_at = now() WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(service.reconcile_once().await.unwrap());

    let spans = telemetry.spans("outlook.sync.reconcile");
    assert_eq!(spans[0]["outlook.outcome"], "deferred");
    assert_eq!(spans[0]["outlook.defer_reason"], "calendar_parts");
    assert_eq!(spans[0]["outlook.defer_seconds"], "30");
    assert_eq!(spans[1]["outlook.outcome"], "imported");
    assert_eq!(spans[1]["outlook.calendar_parts_unavailable"], "true");
    assert_eq!(
        telemetry
            .events("outlook invitation imported without calendar parts")
            .len(),
        1
    );
    let stored = sqlx::query_scalar!(
        r#"SELECT count(*) AS "stored!" FROM email_messages WHERE link_id = $1 AND provider_id = 'invite'"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(stored, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sync_claims_but_discovery_skip_a_mailbox_that_needs_reauth_until_it_is_cleared(
    db: PgPool,
) {
    let (repo, link) = fixture(&db).await;
    sqlx::query!(
        "INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id) VALUES ($1,$2,1,'folder_catalog','mail')",
        Uuid::now_v7(),
        link
    )
    .execute(&db)
    .await
    .unwrap();
    queue(&db, link, "waiting", 0).await;
    let set_reauth = |needs_reauth: bool| {
        sqlx::query!(
            "UPDATE email_links SET needs_reauth = $2 WHERE id = $1",
            link,
            needs_reauth
        )
        .execute(&db)
    };

    set_reauth(true).await.unwrap();
    // Discovery is the probe that asks for a token again.
    let probe = repo
        .claim_catalog(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    repo.release_catalog(&probe, email_core::mailbox::SyncRetry::Local(0))
        .await
        .unwrap();
    assert!(
        repo.claim_stream(Uuid::now_v7(), StreamClaim::LongestDue)
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
    assert!(
        repo.claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );

    set_reauth(false).await.unwrap();
    // The legacy flag-only write has no inline recovery; run its bounded sweep.
    email_core::mailbox::parked_work_recovery::ParkedWorkRecoveryRepository::recover_page(
        &repo, 64,
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        repo.claim_catalog(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_some()
    );
    assert!(
        repo.claim_stream(Uuid::now_v7(), StreamClaim::LongestDue)
            .await
            .unwrap()
            .into_lease()
            .is_some()
    );
    assert!(
        repo.claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_some()
    );
}

/// Ends the current claim as a worker that stopped would: its lease runs out.
async fn expire_lease(db: &PgPool, link: Uuid, provider_id: &str) {
    sqlx::query!(
        "UPDATE email_message_reconciliation SET lease_until = now() - interval '1 second' WHERE link_id = $1 AND provider_id = $2",
        link,
        provider_id
    )
    .execute(db)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_message_whose_claims_keep_ending_unfinished_is_abandoned_unread_until_it_changes(
    db: PgPool,
) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "fatal", 0).await;
    for claimed_after in 0..5 {
        let lease = repo
            .claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .unwrap();
        assert_eq!(lease.unfinished_claims, claimed_after);
        expire_lease(&db, link, "fatal").await;
    }
    // A read would take an answer from the provider, which has none.
    let service = sync(&repo, Provider::answering(Vec::new()));

    assert!(service.reconcile_once().await.is_err());

    let abandoned = row(&db, link, "fatal").await;
    assert!(abandoned.abandoned);
    assert_eq!(abandoned.attempts, 0);
    assert!(
        repo.claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
    assert_eq!(
        outcomes(&telemetry),
        [("abandoned".into(), "unfinished".into(), None)]
    );
    let events = telemetry.events("mailbox message abandoned");
    let [(level, fields)] = events.as_slice() else {
        panic!("expected one abandonment, got {events:?}");
    };
    assert_eq!(*level, tracing::Level::WARN);
    assert_eq!(fields["link_id"], link.to_string());
    assert_eq!(fields["attempts"], "6");
    assert_eq!(fields["defer_reason"], "unfinished");

    // A new change from the provider queues it again from scratch.
    let stream = repo
        .claim_stream(Uuid::now_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    repo.commit_page(
        &stream,
        &MailboxChangePage {
            changed: vec![ProviderId::new("fatal").unwrap()],
            removed: Vec::new(),
            position: StreamPosition::Checkpoint(StreamToken::new("next".into())),
            reader_revision: 1,
        },
        POLL_INTERVALS,
    )
    .await
    .unwrap();
    let revived = repo
        .claim_message(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert_eq!(revived.provider_id.as_str(), "fatal");
    assert_eq!((revived.attempts, revived.unfinished_claims), (1, 0));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_change_during_an_unfinished_claim_is_read_with_a_fresh_count(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "changed", 0).await;
    for _ in 0..4 {
        repo.claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .unwrap();
        expire_lease(&db, link, "changed").await;
    }
    // The fifth claim's worker stops too, but a new change to the message
    // arrives while it still holds the lease.
    repo.claim_message(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    let stream = repo
        .claim_stream(Uuid::now_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    repo.commit_page(
        &stream,
        &MailboxChangePage {
            changed: vec![ProviderId::new("changed").unwrap()],
            removed: Vec::new(),
            position: StreamPosition::Checkpoint(StreamToken::new("next".into())),
            reader_revision: 1,
        },
        POLL_INTERVALS,
    )
    .await
    .unwrap();
    expire_lease(&db, link, "changed").await;
    let service = sync(
        &repo,
        Provider::answering(vec![Ok(Some(snapshot(
            link,
            "changed",
            MailboxState::default(),
            "v2",
        )))]),
    );

    assert!(service.reconcile_once().await.unwrap());

    assert!(
        repo.claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_recorded_outcome_starts_the_count_of_unfinished_claims_over(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    queue(&db, link, "flaky", 0).await;
    for _ in 0..4 {
        repo.claim_message(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .unwrap();
        expire_lease(&db, link, "flaky").await;
    }
    let service = sync(
        &repo,
        Provider::answering(vec![Err(EmailApiError::Conflict)]),
    );

    // Four unfinished claims are under the limit, so the fifth reads the
    // message, and its failure is an outcome.
    assert!(service.reconcile_once().await.is_err());
    assert!(!row(&db, link, "flaky").await.abandoned);
    sqlx::query!(
        "UPDATE email_message_reconciliation SET available_at = now() WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();

    let next = repo
        .claim_message(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert_eq!(next.unfinished_claims, 0);
}
