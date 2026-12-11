use super::*;
use email_api_client_core::models::{
    EmailApiError, GateLimit, MailFolderCatalog, MailboxMessage, RateLimitOrigin, RoundStart,
    StreamPosition,
};
use email_api_client_core::request_count;
use email_core::mailbox::progress::MailboxProgressService;
use email_core::mailbox::projection::ProjectionClaim;
use email_core::mailbox::projection::{MailboxProjectionRepository, ProjectionEvent};
use email_core::telemetry_capture::Telemetry;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Provider double: answers message reads in order, sending `requests` Graph
/// requests for each, and reports a fixed admitted-request count.
#[derive(Default)]
struct Provider {
    messages: Mutex<VecDeque<Result<Option<MailboxMessage>, EmailApiError>>>,
    pages: Mutex<VecDeque<Result<MailboxChangePage, EmailApiError>>>,
    requests: u32,
}

impl Provider {
    fn answering(messages: Vec<Result<Option<MailboxMessage>, EmailApiError>>) -> Self {
        Self {
            messages: Mutex::new(messages.into()),
            requests: 2,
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
        self.pages.lock().unwrap().pop_front().unwrap()
    }
    async fn message(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: &[MailFolder],
    ) -> Result<Option<MailboxMessage>, EmailApiError> {
        for _ in 0..self.requests {
            request_count::record_sent();
        }
        self.messages.lock().unwrap().pop_front().unwrap()
    }
    async fn admitted_requests(&self, _: MailboxKey) -> Option<u64> {
        Some(42)
    }
}

/// Live and import reads answer from the same queues.
fn sync(
    repo: &PgMailboxSync,
    provider: Provider,
) -> MailboxSyncService<PgMailboxSync, Shared<Provider>, PgMailboxSync> {
    let provider = Shared(Arc::new(provider));
    MailboxSyncService::new(repo.clone(), provider.clone(), provider, repo.clone())
}

/// `attempts` is what the row had before its next claim adds one.
async fn queue(db: &PgPool, link: Uuid, provider_id: &str, is_import: bool, attempts: i32) {
    sqlx::query!(
        "INSERT INTO email_message_reconciliation (link_id,generation,provider_id,is_import,attempts) VALUES ($1,1,$2,$3,$4)",
        link,
        provider_id,
        is_import,
        attempts
    )
    .execute(db)
    .await
    .unwrap();
}

/// A mailbox whose only folder and catalog finished enumerating.
async fn enumerated_mailbox(db: &PgPool) -> (PgMailboxSync, Uuid) {
    let (repo, link) = super::super::test::fixture(db).await;
    sqlx::query!(
        "UPDATE email_sync_streams SET initial_complete = true, attachments_rechecked = true WHERE link_id = $1",
        link
    )
    .execute(db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete) VALUES ($1,$2,1,'folder_catalog','mail',true)",
        macro_uuid::generate_uuid_v7(),
        link
    )
    .execute(db)
    .await
    .unwrap();
    (repo, link)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn import_completes_once_when_its_last_import_row_settles(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = enumerated_mailbox(&db).await;
    // Import rows settle on their first read that Graph answers 404.
    queue(&db, link, "first", true, 0).await;
    queue(&db, link, "second", true, 0).await;
    let service = sync(
        &repo,
        Provider::answering(vec![Ok(None), Ok(None), Ok(None)]),
    );

    assert!(service.reconcile_once().await.unwrap());
    assert!(telemetry.events("outlook import completed").is_empty());
    assert!(service.reconcile_once().await.unwrap());
    // A live change after the import must not report it again.
    queue(&db, link, "live", false, 2).await;
    assert!(service.reconcile_once().await.unwrap());

    let completed = telemetry.events("outlook import completed");
    let [(level, fields)] = completed.as_slice() else {
        panic!("expected one completion, got {completed:?}");
    };
    assert_eq!(*level, tracing::Level::INFO);
    assert_eq!(fields["link_id"], link.to_string());
    assert_eq!(fields["sync_generation"], "1");
    assert_eq!(fields["folders"], "1");
    assert_eq!(fields["messages"], "0");
    assert_eq!(fields["graph_calls"], "42");
    assert!(fields.contains_key("duration_seconds"));
    let reconciled = telemetry.spans("outlook.sync.reconcile");
    assert_eq!(reconciled.len(), 3);
    assert!(
        reconciled
            .iter()
            .all(|span| span["outlook.outcome"] == "absent")
    );
    assert_eq!(reconciled[0]["outlook.is_import"], "true");
    assert_eq!(reconciled[0]["outlook.attempts"], "1");
    assert_eq!(reconciled[0]["outlook.graph_calls"], "2");
    let ProjectionClaim::Acquired(completion) = repo
        .claim_projection(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
    else {
        panic!("expected a projection lease");
    };
    assert!(matches!(completion.event, ProjectionEvent::ImportCompleted));
    assert_eq!(completion.mailbox.link_id, link);
    assert!(completion.from_current_generation);
    assert!(matches!(
        repo.claim_projection(macro_uuid::generate_uuid_v7())
            .await
            .unwrap(),
        ProjectionClaim::Idle | ProjectionClaim::Progress
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn workers_finishing_the_last_rows_together_report_one_completion(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = enumerated_mailbox(&db).await;
    queue(&db, link, "first", true, 2).await;
    queue(&db, link, "second", true, 2).await;
    let first = sync(&repo, Provider::answering(vec![Ok(None)]));
    let second = sync(&repo, Provider::answering(vec![Ok(None)]));

    let (a, b) = tokio::join!(first.reconcile_once(), second.reconcile_once());

    assert!(a.unwrap() && b.unwrap());
    assert_eq!(telemetry.events("outlook import completed").len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_empty_import_persists_one_completion_and_rolls_it_back_with_the_import(db: PgPool) {
    let (repo, link) = enumerated_mailbox(&db).await;
    let mailbox = MailboxKey {
        link_id: link,
        sync_generation: 1,
        grant_generation: 1,
    };
    let mut tx = db.begin().await.unwrap();
    assert!(
        PgMailboxSync::settle_import(&mut tx, mailbox)
            .await
            .unwrap()
            .completed_import()
    );
    tx.rollback().await.unwrap();
    assert!(matches!(
        repo.claim_projection(macro_uuid::generate_uuid_v7())
            .await
            .unwrap(),
        ProjectionClaim::Idle | ProjectionClaim::Progress
    ));

    let mut tx = db.begin().await.unwrap();
    assert!(
        PgMailboxSync::settle_import(&mut tx, mailbox)
            .await
            .unwrap()
            .completed_import()
    );
    assert!(
        !PgMailboxSync::settle_import(&mut tx, mailbox)
            .await
            .unwrap()
            .completed_import()
    );
    tx.commit().await.unwrap();
    let ProjectionClaim::Acquired(completion) = repo
        .claim_projection(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
    else {
        panic!("expected a projection lease");
    };
    assert!(matches!(completion.event, ProjectionEvent::ImportCompleted));
    assert_eq!(completion.mailbox.link_id, link);
    assert!(matches!(
        repo.claim_projection(macro_uuid::generate_uuid_v7())
            .await
            .unwrap(),
        ProjectionClaim::Idle | ProjectionClaim::Progress
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deferrals_name_their_reason_and_gate_refusals_stay_quiet(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = super::super::test::fixture(&db).await;
    // A live change whose message Graph does not return yet is read again.
    // Live rows are claimed first, so it takes the first answer.
    for (id, is_import) in [
        ("moving", false),
        ("window", true),
        ("graph", true),
        ("token", true),
    ] {
        queue(&db, link, id, is_import, 0).await;
    }
    let service = sync(
        &repo,
        Provider::answering(vec![
            Ok(None),
            Err(EmailApiError::RateLimited {
                retry_after: Some(Duration::from_secs(12)),
                origin: RateLimitOrigin::Gate(GateLimit::Window),
            }),
            Err(EmailApiError::RateLimited {
                retry_after: Some(Duration::from_secs(7)),
                origin: RateLimitOrigin::Provider { concurrency: false },
            }),
            Err(EmailApiError::CredentialsUnavailable {
                message: "authentication unavailable".into(),
            }),
        ]),
    );

    for _ in 0..4 {
        assert!(service.reconcile_once().await.is_err());
    }

    let spans = telemetry.spans("outlook.sync.reconcile");
    let reasons: Vec<_> = spans
        .iter()
        .map(|span| {
            (
                span["outlook.outcome"].as_str(),
                span["outlook.defer_reason"].as_str(),
                span["outlook.defer_seconds"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        reasons,
        [
            ("deferred", "location_unsettled", "30"),
            ("deferred", "gate_window", "12"),
            ("deferred", "graph_throttled", "7"),
            ("deferred", "token_unavailable", "30"),
        ]
    );
    assert!(
        spans
            .iter()
            .all(|span| !span.contains_key("otel.status_description"))
    );
    let deferrals = telemetry.events("mailbox sync work deferred");
    let levels: Vec<_> = deferrals
        .iter()
        .map(|(level, fields)| {
            (
                *level,
                fields["defer_reason"].as_str(),
                fields["link_id"].clone(),
            )
        })
        .collect();
    assert_eq!(
        levels,
        [
            (tracing::Level::WARN, "location_unsettled", link.to_string()),
            (tracing::Level::DEBUG, "gate_window", link.to_string()),
            (tracing::Level::WARN, "graph_throttled", link.to_string()),
            (tracing::Level::WARN, "token_unavailable", link.to_string()),
        ]
    );
    let parked = sqlx::query_scalar!(
        r#"SELECT count(*) AS "parked!" FROM email_message_reconciliation WHERE link_id = $1 AND available_at > now() + interval '10 seconds'"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        parked, 3,
        "the window refusal and both 30-second deferrals are parked"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn enumeration_reports_the_page_it_committed(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = super::super::test::fixture(&db).await;
    let provider = Provider::default();
    provider
        .pages
        .lock()
        .unwrap()
        .push_back(Ok(super::super::test::page()));
    let service = sync(&repo, provider);

    assert!(service.enumerate_once().await.unwrap());

    let spans = telemetry.spans("outlook.sync.enumerate");
    let [span] = spans.as_slice() else {
        panic!("expected one enumerate span, got {spans:?}");
    };
    assert_eq!(span["mailbox.link_id"], link.to_string());
    assert_eq!(span["outlook.stream_kind"], "mail_folder");
    let stream = sqlx::query_scalar!(
        "SELECT id FROM email_sync_streams WHERE link_id = $1 AND kind = 'mail_folder'",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(span["outlook.stream_id"], stream.to_string());
    assert_eq!(span["outlook.outcome"], "imported");
    assert_eq!(span["outlook.page_items"], "4");
    assert_eq!(span["outlook.rows_queued"], "3");
    assert_eq!(span["outlook.delta_advanced"], "true");
    assert_eq!(span["outlook.folder_initial_complete"], "true");
    assert_eq!(span["outlook.import_round"], "true");
    assert!(span["outlook.due_ms"].parse::<i64>().unwrap() >= 0);
    assert_eq!(
        span["outlook.poll_interval_seconds"], "120",
        "the mailbox has no subscription"
    );
    assert!(matches!(
        super::super::test::page().position,
        StreamPosition::Checkpoint(_)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn persistence_errors_name_their_sqlstate(db: PgPool) {
    let mut connection = db.acquire().await.unwrap();
    sqlx::query_scalar!("SELECT set_config('statement_timeout', '1', false)")
        .fetch_one(&mut *connection)
        .await
        .unwrap();
    let failure = sqlx::query_scalar!(r#"SELECT 1 AS "one!" FROM pg_sleep(1)"#)
        .fetch_one(&mut *connection)
        .await
        .unwrap_err();

    let error = super::super::db_error(failure);

    assert_eq!(
        error.to_string(),
        "mailbox persistence is unavailable: sqlstate 57014"
    );
    assert_eq!(
        email_core::mailbox::telemetry::defer_reason(&error),
        "persistence"
    );
    // A value the database refuses is the data's fault, not an outage.
    let refused = sqlx::query_scalar!(r#"SELECT $1::text AS "text!""#, "a\0b")
        .fetch_one(&db)
        .await
        .unwrap_err();
    let error = super::super::db_error(refused);
    assert_eq!(
        error.to_string(),
        "mailbox data cannot be stored: sqlstate 22021"
    );
    assert_eq!(
        email_core::mailbox::telemetry::defer_reason(&error),
        "unstorable"
    );
    // Projection effects that fail outside the database are reported apart.
    assert_eq!(
        email_core::mailbox::telemetry::defer_reason(&MailboxError::Effect(
            email_core::mailbox::EffectFailure::Downstream
        )),
        "effect"
    );
}

/// Projection effects whose view refresh waits on an attachment upload.
struct PendingUpload(Uuid);

impl email_core::mailbox::projection::MailboxProjectionEffects for PendingUpload {
    async fn import_completed(
        &self,
        link: Uuid,
        viewers: &std::collections::HashSet<macro_user_id::user_id::MacroUserIdStr<'static>>,
    ) -> Result<(), MailboxError> {
        self.refresh(link, viewers).await
    }
    async fn label_catalog_changed(
        &self,
        link: Uuid,
        viewers: &std::collections::HashSet<macro_user_id::user_id::MacroUserIdStr<'static>>,
    ) -> Result<(), MailboxError> {
        self.refresh(link, viewers).await
    }
    async fn publish(&self, _: email_core::events::EmailMacroEvent) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn refresh(
        &self,
        _: Uuid,
        _: &std::collections::HashSet<macro_user_id::user_id::MacroUserIdStr<'static>>,
    ) -> Result<(), MailboxError> {
        Err(MailboxError::Effect(
            email_core::mailbox::EffectFailure::AttachmentUploadPending {
                attachment_id: self.0,
                claim_age_seconds: 42,
            },
        ))
    }
    async fn notify(
        &self,
        _: email_core::mailbox::projection::MailboxNotification,
    ) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn contacts(
        &self,
        _: email_core::mailbox::projection::CorrespondenceProjection,
    ) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn attachments(
        &self,
        _: MailboxKey,
        _: &email_core::mailbox::projection::ProjectionContext,
        _: bool,
    ) -> Result<(), MailboxError> {
        Ok(())
    }
    async fn invitations(
        &self,
        _: Uuid,
        _: &[email_core::models::calendar_invitation::CalendarInvitation],
    ) -> Result<(), MailboxError> {
        Ok(())
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn effect_deferrals_name_the_effect_and_its_attachment(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = super::super::test::fixture(&db).await;
    sqlx::query!(
        "INSERT INTO email_projection_outbox (id,link_id,generation,payload,attempts) VALUES ($1,$2,1,$3,4)",
        macro_uuid::generate_uuid_v7(),
        link,
        serde_json::json!({"kind": "link_changed"})
    )
    .execute(&db)
    .await
    .unwrap();
    let attachment = Uuid::from_u128(7);
    let service = email_core::mailbox::projection::MailboxProjectionService::new(
        repo,
        PendingUpload(attachment),
    );

    assert!(matches!(
        service.project_once().await,
        Err(MailboxError::Effect(_))
    ));

    let spans = telemetry.spans("outlook.sync.project");
    let fields: Vec<_> = spans
        .iter()
        .map(|span| {
            (
                span["outlook.attempts"].as_str(),
                span["outlook.defer_reason"].as_str(),
                span["outlook.effect"].as_str(),
                span["outlook.attachment_id"].clone(),
            )
        })
        .collect();
    assert_eq!(
        fields,
        [(
            "5",
            "effect",
            "attachment_upload_pending",
            attachment.to_string()
        )]
    );
    let deferrals = telemetry.events("mailbox sync work deferred");
    let logged: Vec<_> = deferrals
        .iter()
        .map(|(level, fields)| {
            (
                *level,
                fields["attachment_id"].clone(),
                fields["error"].clone(),
            )
        })
        .collect();
    assert_eq!(
        logged,
        [(
            tracing::Level::WARN,
            attachment.to_string(),
            "a mailbox projection effect is unavailable: attachment upload claimed 42 s ago"
                .to_owned()
        )]
    );
}

async fn outlook_link(db: &PgPool, email: &str, active: bool, needs_reauth: bool) -> Uuid {
    let link = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider,grant_generation,is_sync_active,needs_reauth)
        VALUES ($1,$2,$3,$4,'OUTLOOK',1,$5,$6)"#,
        link,
        format!("macro|{email}"),
        format!("owner-{email}"),
        email,
        active,
        needs_reauth
    )
    .execute(db)
    .await
    .unwrap();
    link
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn health_snapshot_counts_the_current_queue_streams_and_recent_imports(db: PgPool) {
    let (repo, active) = super::super::test::fixture(&db).await;
    sqlx::query!(
        r#"INSERT INTO email_message_reconciliation (link_id,generation,provider_id,is_import,available_at,lease_id,lease_until) VALUES
            ($1,1,'due',true,now() - interval '90 seconds',NULL,NULL),
            ($1,1,'parked',true,now() + interval '600 seconds',NULL,NULL),
            ($1,1,'leased',true,now() - interval '10 seconds',$2,now() + interval '60 seconds'),
            ($1,0,'old generation',true,now() - interval '1 hour',NULL,NULL)"#,
        active,
        macro_uuid::generate_uuid_v7()
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO email_mailbox_import_minutes (link_id,minute,imported,last_imported_at) VALUES
            ($1,date_trunc('minute',now() - interval '2 minutes'),5,now() - interval '100 seconds'),
            ($1,date_trunc('minute',now() - interval '10 minutes'),7,now() - interval '10 minutes'),
            ($1,date_trunc('minute',now() - interval '2 days'),9,now() - interval '2 days')"#,
        active
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,next_run_at,initial_complete,lease_id,lease_until) VALUES
            ($2,$1,1,'mail_folder','waiting round',now() - interval '400 seconds',false,NULL,NULL),
            ($3,$1,1,'mail_folder','leased round',now() - interval '900 seconds',false,$5,now() + interval '60 seconds'),
            ($4,$1,1,'mail_folder','finished folder',now() - interval '1200 seconds',true,NULL,NULL)"#,
        active,
        macro_uuid::generate_uuid_v7(),
        macro_uuid::generate_uuid_v7(),
        macro_uuid::generate_uuid_v7(),
        macro_uuid::generate_uuid_v7()
    )
    .execute(&db)
    .await
    .unwrap();
    let paused = outlook_link(&db, "paused@example.com", false, true).await;
    queue(&db, paused, "waiting", true, 0).await;
    outlook_link(&db, "idle@example.com", false, false).await;
    sqlx::query!(
        "INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider) VALUES ($1,'macro|gmail@example.com','gmail-owner','gmail@example.com','GMAIL')",
        macro_uuid::generate_uuid_v7()
    )
    .execute(&db)
    .await
    .unwrap();

    let backlogs = repo.backlogs().await.unwrap();

    assert_eq!(backlogs.len(), 2, "{backlogs:?}");
    let active_backlog = backlogs.iter().find(|b| b.link_id == active).unwrap();
    assert_eq!(
        (
            active_backlog.queued,
            active_backlog.parked,
            active_backlog.leased,
            active_backlog.streams_incomplete,
            active_backlog.imported_5m,
            active_backlog.sync_active,
            active_backlog.needs_reauth,
        ),
        (3, 1, 1, 3, 5, true, false)
    );
    assert!(
        (400..=402).contains(&active_backlog.import_round_wait_seconds),
        "the longest-due unclaimed round: {active_backlog:?}"
    );
    assert!((90..=92).contains(&active_backlog.oldest_waiting_seconds));
    assert!((598..=600).contains(&active_backlog.parked_until_max_seconds));
    assert!(matches!(
        active_backlog.seconds_since_last_import,
        Some(100..=102)
    ));
    let paused_backlog = backlogs.iter().find(|b| b.link_id == paused).unwrap();
    assert_eq!(
        (
            paused_backlog.queued,
            paused_backlog.parked,
            paused_backlog.oldest_waiting_seconds,
            paused_backlog.parked_until_max_seconds,
            paused_backlog.imported_5m,
            paused_backlog.seconds_since_last_import,
            paused_backlog.sync_active,
            paused_backlog.needs_reauth,
        ),
        (1, 0, 0, 0, 0, None, false, true)
    );
    let retained = sqlx::query_scalar!(
        r#"SELECT count(*) AS "rows!" FROM email_mailbox_import_minutes WHERE link_id = $1"#,
        active
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(retained, 2, "counts older than a day are dropped");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_folder_line_counts_what_a_claim_could_take_with_the_longest_wait(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Outlook);
    let active = outlook_link(&db, "active@example.com", true, false).await;
    let paused = outlook_link(&db, "paused@example.com", true, true).await;
    sqlx::query!(
        r#"INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete,next_run_at,lease_id,lease_until,provider_retry_at,parked_at)
        SELECT gen_random_uuid(), link_id, generation, kind, scope_id, initial_complete, now() - make_interval(secs => due_seconds_ago), lease_id, lease_until, provider_retry_at, parked_at
        FROM (VALUES
            ($1::uuid, 1::bigint, 'mail_folder', 'polled long ago', true, 300.0::float8, NULL::uuid, NULL::timestamptz, now() - interval '75 seconds', NULL::timestamptz),
            ($1, 1, 'mail_folder', 'polled lately', true, 60.0, NULL, NULL, NULL, NULL),
            ($1, 1, 'mail_folder', 'not due', true, -60.0, NULL, NULL, NULL, NULL),
            ($1, 1, 'mail_folder', 'claimed', true, 900.0, $3, now() + interval '1 minute', NULL, NULL),
            ($1, 1, 'mail_folder', 'retry deferred', true, 900.0, NULL, NULL, now() + interval '1 minute', NULL),
            ($1, 1, 'mail_folder', 'parked', false, 900.0, NULL, NULL, NULL, now()),
            ($1, 1, 'mail_folder', 'importing', false, 30.0, NULL, NULL, NULL, NULL),
            ($1, 0, 'mail_folder', 'older generation', true, 3600.0, NULL, NULL, NULL, NULL),
            ($1, 1, 'contacts', 'contacts', true, 3600.0, NULL, NULL, NULL, NULL),
            ($2, 1, 'mail_folder', 'needs reauthorization', false, 3600.0, NULL, NULL, NULL, NULL)
        ) AS streams(link_id, generation, kind, scope_id, initial_complete, due_seconds_ago, lease_id, lease_until, provider_retry_at, parked_at)"#,
        active,
        paused,
        macro_uuid::generate_uuid_v7()
    )
    .execute(&db)
    .await
    .unwrap();

    let line = repo.folder_line().await.unwrap();

    assert_eq!((line.polls_due, line.import_rounds_due), (2, 1), "{line:?}");
    assert!(
        (75..=77).contains(&line.oldest_poll_due_seconds),
        "{line:?}"
    );
    assert!(
        (30..=32).contains(&line.oldest_import_round_due_seconds),
        "{line:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn import_counts_from_several_workers_add_up_in_the_snapshot(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link) = super::super::test::fixture(&db).await;
    let first = ImportTally::default();
    let second = ImportTally::default();
    for _ in 0..3 {
        first.record(link, chrono::Utc::now());
    }
    second.record(link, chrono::Utc::now());

    MailboxProgressService::new(repo.clone(), first)
        .flush()
        .await
        .unwrap();
    MailboxProgressService::new(repo.clone(), second.clone())
        .flush()
        .await
        .unwrap();
    // A flush with nothing new writes nothing.
    MailboxProgressService::new(repo.clone(), second)
        .flush()
        .await
        .unwrap();
    let reported = MailboxProgressService::new(repo.clone(), ImportTally::default())
        .report()
        .await
        .unwrap();

    assert_eq!(reported, 1);
    let snapshots = telemetry.events("outlook mailbox health");
    let [(level, fields)] = snapshots.as_slice() else {
        panic!("expected one snapshot, got {snapshots:?}");
    };
    assert_eq!(*level, tracing::Level::INFO);
    assert_eq!(fields["link_id"], link.to_string());
    assert_eq!(fields["imported_5m"], "4");
    assert_eq!(fields["queued"], "0");
    assert_eq!(fields["oldest_waiting_seconds"], "0");
    assert!(fields.contains_key("import_round_wait_seconds"));
    assert_eq!(fields["sync_active"], "true");
    assert!(fields.contains_key("seconds_since_last_import"));
}

/// One page with `ids` changed, ending at a checkpoint.
fn changed(ids: &[&str]) -> Result<MailboxChangePage, EmailApiError> {
    Ok(MailboxChangePage {
        changed: ids.iter().map(|id| ProviderId::new(*id).unwrap()).collect(),
        removed: Vec::new(),
        position: StreamPosition::Checkpoint(StreamToken::new("checkpoint".into())),
        reader_revision: 1,
    })
}

/// Lets the next reconcile of every queued row settle it as gone.
async fn settle_as_absent(db: &PgPool, link: Uuid) {
    sqlx::query!(
        "UPDATE email_message_reconciliation SET attempts = 2 WHERE link_id = $1",
        link
    )
    .execute(db)
    .await
    .unwrap();
}

/// A synced mailbox with a bound subscription attempt whose webhook secret is
/// `secret`; returns the attempt id.
async fn subscribed_mailbox(db: &PgPool) -> (PgMailboxSync, Uuid, Uuid) {
    use email_core::mailbox::watches::MailboxWatchRepository;
    use sha2::{Digest, Sha256};

    let (repo, link) = enumerated_mailbox(db).await;
    sqlx::query!(
        "INSERT INTO email_mailbox_watch_work(link_id) VALUES($1)",
        link
    )
    .execute(db)
    .await
    .unwrap();
    let watch = repo.claim_watch(Uuid::new_v4()).await.unwrap().unwrap();
    let attempt = Uuid::new_v4();
    repo.reserve_watch(
        &watch,
        attempt,
        &Sha256::digest(b"secret"),
        chrono::Utc::now() + chrono::Duration::days(3),
    )
    .await
    .unwrap();
    (repo, link, attempt)
}

/// One webhook delivery announcing a change.
async fn notify(repo: &PgMailboxSync, attempt: Uuid) {
    use email_core::mailbox::watches::{MailboxWatchNotifications, WatchHint, WatchNotification};

    MailboxWatchNotifications::new(repo.clone())
        .receive(
            attempt,
            vec![WatchNotification {
                subscription_id: "sub".into(),
                client_state: "secret".into(),
                hint: WatchHint::Changed,
                message: None,
            }],
        )
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_notified_change_reports_its_wait_and_lag_but_a_polled_change_does_not(db: PgPool) {
    let telemetry = Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link, attempt) = subscribed_mailbox(&db).await;
    let provider = Provider {
        messages: Mutex::new(vec![Ok(None), Ok(None)].into()),
        pages: Mutex::new(
            vec![
                Err(EmailApiError::Transient {
                    message: "Microsoft Graph returned HTTP 503".into(),
                }),
                changed(&["notified"]),
                changed(&["polled"]),
            ]
            .into(),
        ),
        requests: 1,
    };
    let service = sync(&repo, provider);
    let make_due = || {
        sqlx::query!(
            "UPDATE email_sync_streams SET next_run_at = now() WHERE link_id = $1",
            link
        )
        .execute(&db)
    };

    notify(&repo, attempt).await;
    // A deferred read leaves the notification pending for the retry.
    assert!(service.enumerate_once().await.is_err());
    make_due().await.unwrap();
    assert!(service.enumerate_once().await.unwrap());
    settle_as_absent(&db, link).await;
    assert!(service.reconcile_once().await.unwrap());
    // The next poll finds a change no notification announced.
    make_due().await.unwrap();
    assert!(service.enumerate_once().await.unwrap());
    settle_as_absent(&db, link).await;
    assert!(service.reconcile_once().await.unwrap());

    let enumerated = telemetry.spans("outlook.sync.enumerate");
    let [deferred, notified, polled] = enumerated.as_slice() else {
        panic!("expected three enumerate spans, got {enumerated:?}");
    };
    assert_eq!(deferred["outlook.outcome"], "deferred");
    assert!(deferred.contains_key("outlook.notification_wait_ms"));
    assert!(notified.contains_key("outlook.notification_wait_ms"));
    assert!(!polled.contains_key("outlook.notification_wait_ms"));
    let reconciled = telemetry.spans("outlook.sync.reconcile");
    let [notified, polled] = reconciled.as_slice() else {
        panic!("expected two reconcile spans, got {reconciled:?}");
    };
    assert_eq!(notified["outlook.outcome"], "absent");
    assert!(notified.contains_key("outlook.notification_lag_ms"));
    assert_eq!(polled["outlook.outcome"], "absent");
    assert!(!polled.contains_key("outlook.notification_lag_ms"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sync_work_a_notification_made_due_joins_the_webhook_trace_but_retries_do_not(db: PgPool) {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing_subscriber::layer::SubscriberExt as _;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("email-test"))),
    );
    let (repo, link, attempt) = subscribed_mailbox(&db).await;
    let service = sync(
        &repo,
        Provider {
            messages: Mutex::new(
                vec![
                    Err(EmailApiError::Transient {
                        message: "Microsoft Graph returned HTTP 503".into(),
                    }),
                    Ok(None),
                ]
                .into(),
            ),
            pages: Mutex::new(vec![changed(&["notified"])].into()),
            requests: 1,
        },
    );
    // A callsite another test thread registered first can keep a cached
    // "never" interest; recompute it before the measured calls.
    tracing::callsite::rebuild_interest_cache();

    notify(&repo, attempt).await;
    assert!(service.enumerate_once().await.unwrap());
    settle_as_absent(&db, link).await;
    assert!(service.reconcile_once().await.is_err());
    sqlx::query!(
        "UPDATE email_message_reconciliation SET available_at = now() WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(service.reconcile_once().await.unwrap());

    let spans = exporter.get_finished_spans().unwrap();
    let named = |name: &str| {
        spans
            .iter()
            .find(|span| span.name == name)
            .unwrap_or_else(|| panic!("no {name} span in {spans:?}"))
    };
    let notified = named("outlook.subscription.notify");
    let enumerated = named("outlook.sync.enumerate");
    let reconciled: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "outlook.sync.reconcile")
        .collect();
    let [first, retry] = reconciled.as_slice() else {
        panic!("expected two reconcile spans, got {reconciled:?}");
    };
    let trace = notified.span_context.trace_id();
    assert_eq!(enumerated.span_context.trace_id(), trace);
    assert_eq!(enumerated.parent_span_id, notified.span_context.span_id());
    assert_eq!(first.span_context.trace_id(), trace);
    assert_eq!(first.parent_span_id, notified.span_context.span_id());
    assert_ne!(retry.span_context.trace_id(), trace);
}
