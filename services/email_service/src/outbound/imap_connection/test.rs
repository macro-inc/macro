use super::*;
use imap_engine::domain::models::{Endpoint, Login, Secret, TlsMode};
use macro_db_migrator::MACRO_DB_MIGRATIONS;

async fn owner(db: &PgPool) -> MacroUserIdStr<'static> {
    let macro_id = MacroUserIdStr::try_from("macro|owner@example.com").unwrap();
    let id = Uuid::from_u128(1);
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
            VALUES ($1, 'macro|owner@example.com', 'owner@example.com', 'cus_imap')
        "#,
        id,
    )
    .execute(db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
            VALUES ('macro|owner@example.com', 'owner@example.com', $1)
        "#,
        id,
    )
    .execute(db)
    .await
    .unwrap();
    macro_id
}
fn input(id: u128) -> ImapConnectRequest {
    let login = Login {
        endpoint: Endpoint {
            host: "mail.example.com".into(),
            port: 993,
            tls: TlsMode::Implicit,
            username: "owner@example.com".into(),
        },
        password: Secret("secret".into()),
    };
    ImapConnectRequest {
        request_id: Uuid::from_u128(id),
        link_id: None,
        email_address: owner_email(),
        imap: login.clone(),
        smtp: login,
        confirmed_hosts: vec!["mail.example.com".into()],
        display_name: None,
    }
}
fn owner_email() -> EmailStr<'static> {
    address("owner@example.com")
}
fn address(email: &str) -> EmailStr<'static> {
    EmailStr::try_from(email.to_owned()).unwrap()
}
fn reconnect_input(link: Uuid) -> ImapConnectRequest {
    ImapConnectRequest {
        link_id: Some(link),
        ..input(9)
    }
}
fn at(id: u128, email: &str) -> ImapConnectRequest {
    ImapConnectRequest {
        email_address: address(email),
        ..input(id)
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn promotion_is_inactive_until_activated_replayable_and_cannot_resurrect_disconnected_links(
    db: PgPool,
) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let request = input(2);
    let verification = Verification {
        id: Uuid::from_u128(3),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    let attempt = repo
        .reserve(&actor, "owner", &request, &owner_email(), &verification)
        .await
        .unwrap();
    let active = sqlx::query_scalar!(
        r#"
        SELECT
            is_sync_active
        FROM
            email_links
        WHERE
            id = $1
        "#,
        attempt.binding.link_id,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!active);
    assert!(
        repo.attempt(
            &MacroUserIdStr::try_from("macro|other@example.com").unwrap(),
            request.request_id
        )
        .await
        .unwrap()
        .is_none()
    );
    let attempt_lease = repo.lease(&attempt).await.unwrap();
    assert_eq!(
        repo.activate(&attempt_lease).await.unwrap(),
        attempt.binding.link_id
    );
    assert_eq!(
        repo.activate(&attempt_lease).await.unwrap(),
        attempt.binding.link_id
    );
    let streams = sqlx::query_scalar!(
        r#"
        SELECT
            count(*) AS "count!"
        FROM
            email_sync_streams
        WHERE
            link_id = $1
            AND kind = 'folder_catalog'
        "#,
        attempt.binding.link_id,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(streams, 1);
    sqlx::query!(
        r#"
        UPDATE
            email_links
        SET
            is_sync_active = false,
            sync_generation = sync_generation + 1,
            disconnect_requested_at = now()
        WHERE
            id = $1
        "#,
        attempt.binding.link_id,
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(matches!(
        repo.attempt(&actor, request.request_id).await,
        Err(ImapConnectionError::Changed)
    ));
    assert!(matches!(
        repo.preflight(&actor, &reconnect_input(attempt.binding.link_id))
            .await,
        Err(ImapConnectionError::Changed)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reservation_serializes_provider_collisions_and_abandons_only_inactive_provisional_links(
    db: PgPool,
) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let verification = Verification {
        id: Uuid::from_u128(3),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    repo.preflight(&actor, &input(9)).await.unwrap();
    assert!(matches!(
        repo.preflight(&actor, &reconnect_input(Uuid::now_v7()))
            .await,
        Err(ImapConnectionError::Changed)
    ));
    let attempt = repo
        .reserve(&actor, "owner", &input(2), &owner_email(), &verification)
        .await
        .unwrap();
    assert!(matches!(
        crate::outbound::mailbox_init::lock_gmail_connection(
            &mut *db.acquire().await.unwrap(),
            actor.as_ref(),
            actor.email_str()
        )
        .await,
        Err(email::domain::mailbox::initialization::InitializationError::IdentityConflict)
    ));
    let lease = repo.lease(&attempt).await.unwrap();
    repo.abandon(&lease).await.unwrap();
    let exists = sqlx::query_scalar!(
        r#"
        SELECT
            EXISTS (
                SELECT
                    1
                FROM
                    email_links
                WHERE
                    id = $1) AS "exists!"
        "#,
        attempt.binding.link_id,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!exists);
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
            VALUES ($1, 'macro|owner@example.com', 'owner', 'owner@example.com', 'GMAIL')
        "#,
        Uuid::from_u128(4),
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(matches!(
        repo.preflight(&actor, &input(9)).await,
        Err(ImapConnectionError::ProviderConflict)
    ));
    assert!(matches!(
        repo.reserve(&actor, "owner", &input(5), &owner_email(), &verification)
            .await,
        Err(ImapConnectionError::ProviderConflict)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reservation_rejects_a_reused_request_id_without_leaving_a_link(db: PgPool) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let input = input(2);
    let verification = Verification {
        id: Uuid::from_u128(3),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    let previous_link = Uuid::from_u128(4);
    sqlx::query!(
        r#"
        INSERT INTO email_imap_connection_attempts
            (id, user_id, credential_owner, email, link_id, verification_id,
             sync_generation, grant_generation, completed)
        VALUES ($1, $2, 'owner', $3, $4, $5, 1, 1, true)
        "#,
        input.request_id,
        actor.as_ref(),
        actor.email_str(),
        previous_link,
        verification.id,
    )
    .execute(&db)
    .await
    .unwrap();

    assert!(matches!(
        repo.reserve(&actor, "owner", &input, &owner_email(), &verification)
            .await,
        Err(ImapConnectionError::Changed)
    ));
    let links = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_links WHERE macro_id = $1"#,
        actor.as_ref(),
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(links, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn verified_reconnect_clears_old_health_without_replacing_the_link(db: PgPool) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let verification = Verification {
        id: Uuid::from_u128(3),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    let first = repo
        .reserve(&actor, "owner", &input(2), &owner_email(), &verification)
        .await
        .unwrap();
    let first_lease = repo.lease(&first).await.unwrap();
    repo.activate(&first_lease).await.unwrap();
    sqlx::query!(
        r#"
        UPDATE
            email_links
        SET
            needs_reauth = true
        WHERE
            id = $1
        "#,
        first.binding.link_id,
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO email_imap_link_state (link_id, mailbox_issue, unreadable_messages)
        VALUES ($1, 'credentials_unreadable', 3)
        "#,
        first.binding.link_id,
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        UPDATE email_sync_streams
        SET provider_retry_at = now() + interval '1 hour',
            next_run_at = now() + interval '1 hour'
        WHERE link_id = $1
        "#,
        first.binding.link_id,
    )
    .execute(&db)
    .await
    .unwrap();
    // Reconnect must also preserve a wait owned by a folder or its live pass,
    // rather than only the catalog created by the first activation.
    sqlx::query!(
        r#"
        INSERT INTO email_sync_streams (id, link_id, generation, kind, scope_id, provider_retry_at)
        VALUES ($1, $2, $3, $4, 'retry-folder', now() + interval '2 hours'),
               ($5, $2, $3, $6, 'retry-folder', now() + interval '3 hours')
        "#,
        macro_uuid::generate_uuid_v7(),
        first.binding.link_id,
        first.binding.sync_generation.get(),
        email::domain::mailbox::live_pass::StreamKind::MailFolder.as_str(),
        macro_uuid::generate_uuid_v7(),
        email::domain::mailbox::live_pass::StreamKind::LivePass.as_str(),
    )
    .execute(&db)
    .await
    .unwrap();
    let floor = sqlx::query_scalar!(
        "SELECT max(provider_retry_at) FROM email_sync_streams WHERE link_id = $1",
        first.binding.link_id,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let mut request = input(4);
    request.link_id = Some(first.binding.link_id);
    let attempt = repo
        .reserve(&actor, "owner", &request, &owner_email(), &verification)
        .await
        .unwrap();
    let attempt_lease = repo.lease(&attempt).await.unwrap();
    assert_eq!(
        repo.activate(&attempt_lease).await.unwrap(),
        first.binding.link_id
    );
    let state = sqlx::query!(
        r#"
        SELECT
            l.needs_reauth,
            s.mailbox_issue AS "mailbox_issue?",
            s.unreadable_messages AS "unreadable_messages?",
            l.sync_generation,
            l.grant_generation
        FROM
            email_links l
            LEFT JOIN email_imap_link_state s ON s.link_id = l.id
        WHERE
            l.id = $1
        "#,
        first.binding.link_id,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!state.needs_reauth);
    assert!(state.mailbox_issue.is_none());
    assert_eq!(state.unreadable_messages, Some(0));
    assert_eq!(
        state.sync_generation,
        first.binding.sync_generation.get() + 1
    );
    assert_eq!(
        state.grant_generation,
        first.binding.grant_generation.get() + 1
    );
    let carried = sqlx::query_scalar!(
        "SELECT provider_retry_at FROM email_sync_streams WHERE link_id = $1 AND generation = $2 AND kind = 'folder_catalog'",
        first.binding.link_id,
        state.sync_generation,
    ).fetch_one(&db).await.unwrap();
    assert_eq!(
        carried, floor,
        "a new password must not reset provider pacing"
    );
}

mod multi_address;
mod recovery;
mod sender_name;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reconnect_during_unknown_submission_settles_without_a_second_transmission(db: PgPool) {
    use crate::outbound::email_api::imap::{
        ImapMailboxGateway,
        fake::{Call, FakeImapEngine},
    };
    use email::{
        domain::{
            mailbox::{
                MailboxError,
                drafts::{
                    MailboxDraftService,
                    models::{
                        DraftCheckpoint, DraftClaimMode, DraftFile, DraftLease, DraftStage,
                        PreparedDraft,
                    },
                    ports::{DraftMaterializer, DraftRepository},
                },
            },
            models::{ResolvedDraftInput, UpsertedContacts, UserProvider},
            ports::EmailRepo,
        },
        outbound::{EmailPgRepo, mailbox_pg::PgMailboxSync},
    };
    use email_api_client::domain::models::ProviderId;
    use imap_engine::domain::models::{Binding, Draft, OperationClass, SubmissionOutcome};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };
    use tokio::sync::Notify;

    struct FrozenDraft;
    impl DraftMaterializer for FrozenDraft {
        async fn prepare_draft(&self, _: &DraftLease) -> Result<PreparedDraft, MailboxError> {
            panic!("the original frozen checkpoint must survive reconnect")
        }

        async fn draft_file_bytes(
            &self,
            _: &DraftLease,
            _: &DraftFile,
        ) -> Result<Vec<u8>, MailboxError> {
            panic!("this draft has no attachments")
        }
    }

    struct Transport {
        old_binding: Binding,
        started: Notify,
        release: Notify,
        submits: AtomicUsize,
        replays: AtomicUsize,
    }
    async fn provider(transport: Arc<Transport>, call: Call) -> serde_json::Value {
        let old = call.binding == Some(transport.old_binding);
        match call.method {
            "draft" => serde_json::json!(Draft {
                id: imap_engine::domain::models::MessageId::new(call.args["id"].as_str().unwrap())
                    .unwrap(),
                conversation_id: imap_engine::domain::models::ThreadId::new("conversation")
                    .unwrap(),
                version: "v1".into(),
                is_draft: old,
                app_revision: 1,
                content_fingerprint: "frozen-content".into(),
            }),
            // The engine returns the outcome it already committed; a replay
            // on the new binding never transmits again.
            "submit" if !old => {
                transport.replays.fetch_add(1, Ordering::AcqRel);
                serde_json::json!(SubmissionOutcome::Unknown)
            }
            "submit" => {
                transport.submits.fetch_add(1, Ordering::AcqRel);
                transport.started.notify_one();
                transport.release.notified().await;
                serde_json::json!(SubmissionOutcome::Unknown)
            }
            method => panic!("unexpected engine call: {method}"),
        }
    }

    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let verification = Verification {
        id: Uuid::from_u128(3),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    let initial = repo
        .reserve(&actor, "owner", &input(2), &owner_email(), &verification)
        .await
        .unwrap();
    let link = repo
        .activate(&repo.lease(&initial).await.unwrap())
        .await
        .unwrap();
    let thread = Uuid::now_v7();
    let message = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id,link_id) VALUES ($1,$2)",
        thread,
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let draft: ResolvedDraftInput = serde_json::from_value(serde_json::json!({
        "db_id": message, "thread_db_id": thread, "subject": "Synthetic draft",
        "body_text": "Synthetic body", "to": [], "cc": [], "bcc": [], "actor_id": actor.as_ref()
    }))
    .unwrap();
    EmailPgRepo::new(db.clone())
        .insert_message(
            &draft,
            &UpsertedContacts {
                from_contact_id: None,
                recipients: vec![],
            },
            link,
            None,
            true,
        )
        .await
        .unwrap()
        .unwrap();

    let sync = PgMailboxSync::new(db.clone(), UserProvider::Imap);
    let lease = sync
        .claim_draft(Uuid::now_v7(), DraftClaimMode::All)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    let prepared = serde_json::from_value(serde_json::json!({
        "request": {
            "message": { "db_id": message, "link_id": link, "subject": "Synthetic draft" },
            "from": { "email": "owner@example.com", "name": null, "photo_url": null }
        },
        "files": [], "removals": []
    }))
    .unwrap();
    let checkpoint = DraftCheckpoint {
        revision: lease.revision,
        actor_id: actor.as_ref().to_owned(),
        prepared,
        stage: DraftStage::Ready,
        stage_started_at: chrono::Utc::now(),
        submission_started: false,
        local_contention_retries: 0,
        send_rejection_reason: None,
        send_refusal: None,
        draft: Some(email_api_client::domain::models::ProviderDraft {
            id: ProviderId::new("a").unwrap(),
            conversation_id: ProviderId::new("conversation").unwrap(),
            version: Some("v1".into()),
            is_draft: true,
            app_revision: Some(1),
            content_fingerprint: Some("frozen-content".into()),
            field_digests: Default::default(),
        }),
        completed_files: 0,
        completed_removals: 0,
        transfer: None,
    };
    sync.checkpoint_draft(&lease, &checkpoint).await.unwrap();
    let owner = actor.as_ref();
    sqlx::query!("INSERT INTO email_scheduled_messages (link_id,message_id,send_time,actor_id) VALUES ($1,$2,now(),$3)",link,message,owner).execute(&db).await.unwrap();
    sync.release_draft(&lease, 0).await.unwrap();

    let transport = Arc::new(Transport {
        old_binding: initial.binding,
        started: Notify::new(),
        release: Notify::new(),
        submits: AtomicUsize::new(0),
        replays: AtomicUsize::new(0),
    });
    let engine = FakeImapEngine::new();
    let handled = transport.clone();
    engine.handle(Arc::new(move |call| {
        let transport = handled.clone();
        Box::pin(async move { Some(Ok(provider(transport, call).await)) })
    }));
    let gateway = ImapMailboxGateway {
        engine,
        class: OperationClass::Interactive,
        health: sync.clone(),
    };
    let old_worker = MailboxDraftService::new(sync.clone(), gateway.clone(), FrozenDraft);
    let running = tokio::spawn(async move { old_worker.execute_once().await });
    tokio::time::timeout(Duration::from_secs(10), transport.started.notified())
        .await
        .unwrap();

    let mut reconnect = input(4);
    reconnect.link_id = Some(link);
    let fresh = repo
        .reserve(&actor, "owner", &reconnect, &owner_email(), &verification)
        .await
        .unwrap();
    repo.activate(&repo.lease(&fresh).await.unwrap())
        .await
        .unwrap();
    assert_ne!(
        initial.binding.sync_generation,
        fresh.binding.sync_generation
    );

    let replacement_worker = MailboxDraftService::new(sync, gateway, FrozenDraft);
    // The replacement replays Submit, which reports the committed outcome,
    // then confirms it from the engine's draft.
    assert!(replacement_worker.execute_once().await.unwrap());
    assert_eq!(transport.replays.load(Ordering::Acquire), 1);
    sqlx::query!(
        "UPDATE email_mailbox_drafts SET available_at = now() WHERE message_id = $1",
        message
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(replacement_worker.execute_once().await.unwrap());
    let sent = sqlx::query_scalar!(
        "SELECT sent FROM email_scheduled_messages WHERE message_id = $1",
        message
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(sent);
    transport.release.notify_one();
    let _ = running.await.unwrap();
    assert_eq!(transport.submits.load(Ordering::Acquire), 1);
}
