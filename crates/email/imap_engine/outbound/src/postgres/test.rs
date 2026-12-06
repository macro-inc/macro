mod credential_health;
mod folder_index;
mod reads;
mod restart;
mod send_lifetime;
mod sync_cost;
mod verification;
use super::*;
use chrono::{Duration, Utc};
use imap_engine_core::inbound_ports::ImapMailbox;

#[sqlx::test(migrations = false)]
async fn saturated_loaders_leave_two_connections_after_the_configuration_listener(pool: PgPool) {
    let dedicated = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect_with(pool.connect_options().as_ref().clone())
        .await
        .unwrap();
    let mut listener = sqlx::postgres::PgListener::connect_with(&dedicated)
        .await
        .unwrap();
    listener.listen("imap_pool_reserve_test").await.unwrap();
    let repository = PgRepository::new(dedicated.clone());
    let mut loaders = Vec::new();
    for _ in 0..repository.loading_capacity.available_permits() {
        loaders.push((
            repository.loading_capacity.acquire().await.unwrap(),
            dedicated.acquire().await.unwrap(),
        ));
    }
    let spares = tokio::time::timeout(std::time::Duration::from_secs(1), async {
        let heartbeat = dedicated.acquire().await.unwrap();
        let cleanup = dedicated.acquire().await.unwrap();
        (heartbeat, cleanup)
    })
    .await
    .expect("a live listener and saturated loaders must leave heartbeat and cleanup capacity");
    drop(spares);
    drop(loaders);
    drop(listener);
    drop(repository);
    dedicated.close().await;
}

pub(crate) async fn schema(pool: &PgPool) {
    sqlx::raw_sql(include_str!("test_schema.sql"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../../../macro_db/macro_db_client/migrations/20261203205441_imap_engine_schema.up.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn two_replicas_serialize_commands_and_reject_stale_or_other_provider_bindings(pool: PgPool) {
    schema(&pool).await;
    let link = Uuid::now_v7();
    let second_link = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, provider)
        VALUES
            ($1, 'macro|owner@example.net', 'IMAP'),
            ($2, 'macro|other@example.net', 'GMAIL')
        "#,
        link,
        second_link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let first = PgRepository::new(pool.clone());
    let second = PgRepository::new(pool.clone());
    let verification = Uuid::now_v7();
    first
        .put_verification(VerifiedAccount {
            verification: Verification {
                id: verification,
                expires_at: Utc::now() + Duration::minutes(15),
            },
            user_id: "macro|owner@example.net".into(),
            ciphertext: vec![1, 2, 3],
            consumed_by: None,
        })
        .await
        .unwrap();
    first
        .connect(
            binding,
            "macro|owner@example.net",
            Some(vec![4, 5, 6]),
            verification,
        )
        .await
        .unwrap();
    let mut command = first.acquire(binding).await.unwrap();
    assert!(matches!(
        second.acquire(binding).await,
        Err(Error::AccountBusy)
    ));
    let reader = imap_engine_core::service::Engine::new_for_test(
        imap_engine_core::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        std::sync::Arc::new(PgRepository::new(pool.clone())),
        std::sync::Arc::new(imap_engine_core::service::test::TestCipher),
        std::sync::Arc::new(crate::protocol::ProtocolTransport::new(
            crate::network::Connector::new(Default::default()).unwrap(),
        )),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    assert!(
        reader
            .organization(
                binding,
                OperationClass::Interactive,
                &MessageId::from("absent")
            )
            .await
            .unwrap()
            .is_none()
    );
    first.renew(&command).await.unwrap();
    command.state.sends_today = 7;
    first.save(&mut command).await.unwrap();
    first.release(&command).await.unwrap();
    let visible = second.acquire(binding).await.unwrap();
    assert!(matches!(first.renew(&command).await, Err(Error::Conflict)));
    assert_eq!(visible.state.sends_today, 7);
    // A disconnect request fences provider work even before the link goes inactive.
    sqlx::query!(
        "UPDATE email_links SET disconnect_requested_at = now() WHERE id = $1",
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(second.renew(&visible).await, Err(Error::Conflict)));
    assert!(matches!(
        second.read_scoped(binding, StateSelection::Health).await,
        Err(Error::Conflict)
    ));
    assert!(matches!(
        second.credentials(binding).await,
        Err(Error::Conflict)
    ));
    sqlx::query!(
        "UPDATE email_links SET disconnect_requested_at = NULL WHERE id = $1",
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    second.release(&visible).await.unwrap();
    assert!(matches!(
        second
            .acquire(Binding {
                grant_generation: GrantGeneration::new(2),
                ..binding
            })
            .await,
        Err(Error::Conflict)
    ));
    sqlx::query!(
        r#"
        UPDATE
            email_links
        SET
            sync_generation = 2,
            grant_generation = 2
        WHERE
            id = $1
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(first.acquire(binding).await, Err(Error::Conflict)));
    assert!(matches!(
        first.credentials(binding).await,
        Err(Error::Conflict)
    ));
    assert!(!first.claim_owner(binding, Uuid::now_v7()).await.unwrap());
    let other_verification = Uuid::now_v7();
    first
        .put_verification(VerifiedAccount {
            verification: Verification {
                id: other_verification,
                expires_at: Utc::now() + Duration::minutes(15),
            },
            user_id: "macro|other@example.net".into(),
            ciphertext: vec![1],
            consumed_by: None,
        })
        .await
        .unwrap();
    assert_eq!(
        first
            .connect(
                Binding {
                    link_id: second_link,
                    sync_generation: SyncGeneration::new(1),
                    grant_generation: GrantGeneration::new(1)
                },
                "macro|other@example.net",
                Some(vec![1]),
                other_verification
            )
            .await
            .unwrap_err(),
        Error::Conflict
    );
}

#[sqlx::test(migrations = false)]
async fn connection_owner_takeover_is_fenced_and_old_owner_cannot_release_successor(pool: PgPool) {
    schema(&pool).await;
    let link = Uuid::now_v7();
    let a = Uuid::now_v7();
    let b = Uuid::now_v7();
    let verification = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, provider)
            VALUES ($1, 'owner', 'IMAP')
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let repo = PgRepository::new(pool.clone());
    repo.put_verification(VerifiedAccount {
        verification: Verification {
            id: verification,
            expires_at: Utc::now() + Duration::minutes(15),
        },
        user_id: "owner".into(),
        ciphertext: vec![1],
        consumed_by: None,
    })
    .await
    .unwrap();
    repo.connect(binding, "owner", Some(vec![2]), verification)
        .await
        .unwrap();
    let mut size_limited = repo.acquire(binding).await.unwrap();
    size_limited.state.mailbox_issue =
        Some(email_types::service::link::MailboxIssue::CredentialsUnreadable);
    size_limited.state.unreadable_messages = 6;
    repo.save_health(&mut size_limited).await.unwrap();
    repo.release(&size_limited).await.unwrap();
    // A manual reconnect advances the binding and clears mailbox health
    // without deleting the mailbox index or logging in to a provider here.
    let reconnect = Uuid::now_v7();
    repo.put_verification(VerifiedAccount {
        verification: Verification {
            id: reconnect,
            expires_at: Utc::now() + Duration::minutes(15),
        },
        user_id: "owner".into(),
        ciphertext: vec![3],
        consumed_by: None,
    })
    .await
    .unwrap();
    let binding = Binding {
        sync_generation: SyncGeneration::new(2),
        ..binding
    };
    sqlx::query!(
        r#"
        UPDATE
            email_links
        SET
            sync_generation = 2
        WHERE
            id = $1
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    repo.connect(binding, "owner", Some(vec![3]), reconnect)
        .await
        .unwrap();
    let reconnected = repo.acquire(binding).await.unwrap();
    assert_eq!(reconnected.state.mailbox_issue, None);
    assert_eq!(reconnected.state.unreadable_messages, 0);
    repo.release(&reconnected).await.unwrap();
    // Cancellation during hydration drops the still-uncommitted claim. A peer
    // fails fast on its row lock and can acquire immediately after rollback.
    let (tx, staged) = repo.begin_acquisition(binding).await.unwrap();
    assert!(matches!(
        repo.acquire(binding).await,
        Err(Error::AccountBusy)
    ));
    let first_owner = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        repo.claim_owner(binding, a),
    )
    .await;
    drop(staged);
    drop(tx);
    assert!(
        first_owner
            .expect("first ownership claim must not wait on hydration's non-key lock")
            .unwrap()
    );
    let before = sqlx::query_scalar!(r#"SELECT now() AS "now!""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    let leased = repo.acquire(binding).await.unwrap();
    let after = sqlx::query_scalar!(r#"SELECT now() AS "now!""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    let lease_until = sqlx::query_scalar!(
        r#"
        SELECT
            lease_until
        FROM
            imap_accounts
        WHERE
            link_id = $1
        "#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap();
    let budget = chrono::Duration::from_std(COMMAND_LEASE_BUDGET).unwrap();
    assert!(lease_until >= before + budget && lease_until <= after + budget);
    assert!(SYNC_ROUND_BUDGET < COMMAND_LEASE_BUDGET);
    repo.release(&leased).await.unwrap();
    let before_owner = sqlx::query_scalar!(r#"SELECT now() AS "now!""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(repo.claim_owner(binding, a).await.unwrap());
    let owner_until = sqlx::query_scalar!(
        r#"
        SELECT
            lease_until
        FROM
            imap_account_owners
        WHERE
            link_id = $1
        "#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let now = sqlx::query_scalar!(r#"SELECT now() AS "now!""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(owner_until <= now + chrono::Duration::from_std(OWNER_LEASE_BUDGET).unwrap());
    assert!(owner_until >= before_owner + chrono::Duration::from_std(OWNER_LEASE_BUDGET).unwrap());
    assert!(!repo.claim_owner(binding, b).await.unwrap());
    assert!(repo.claim_owner(binding, a).await.unwrap());
    sqlx::query!(
        r#"
        UPDATE
            imap_account_owners
        SET
            lease_until = now() - interval '1 second'
        WHERE
            link_id = $1
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.claim_owner(binding, b).await.unwrap());
    assert!(!repo.claim_owner(binding, a).await.unwrap());
    repo.release_owner(binding, a).await.unwrap();
    assert!(!repo.claim_owner(binding, a).await.unwrap());
    repo.release_owner(binding, b).await.unwrap();
    assert!(repo.claim_owner(binding, a).await.unwrap());
}

#[sqlx::test(migrations = false)]
async fn consumed_verification_is_scrubbed_and_same_binding_can_replay_after_expiry(pool: PgPool) {
    schema(&pool).await;
    let link = Uuid::now_v7();
    let verification = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, provider)
            VALUES ($1, 'owner', 'IMAP')
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let repo = PgRepository::new(pool.clone());
    repo.put_verification(VerifiedAccount {
        verification: Verification {
            id: verification,
            expires_at: Utc::now() + Duration::minutes(15),
        },
        user_id: "owner".into(),
        ciphertext: vec![1, 2, 3],
        consumed_by: None,
    })
    .await
    .unwrap();
    repo.connect(binding, "owner", Some(vec![9, 8, 7]), verification)
        .await
        .unwrap();
    sqlx::query!(
        r#"
        UPDATE
            imap_verifications
        SET
            expires_at = now() - interval '1 minute'
        WHERE
            id = $1
        "#,
        verification,
    )
    .execute(&pool)
    .await
    .unwrap();
    let receipt = repo.verification(verification).await.unwrap();
    assert!(receipt.ciphertext.is_empty());
    assert_eq!(receipt.consumed_by, Some(link));
    repo.connect(binding, "owner", None, verification)
        .await
        .unwrap();
    assert_eq!(repo.credentials(binding).await.unwrap().1, vec![9, 8, 7]);
    assert_eq!(
        repo.connect(
            Binding {
                grant_generation: GrantGeneration::new(2),
                ..binding
            },
            "owner",
            None,
            verification
        )
        .await
        .unwrap_err(),
        Error::Conflict
    );
}

#[sqlx::test(migrations = false)]
async fn large_mailbox_point_reads_and_writes_preserve_unloaded_rows(pool: PgPool) {
    schema(&pool).await;
    let link = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, provider)
            VALUES ($1, 'macro|owner@example.net', 'IMAP')
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let health = serde_json::to_value(AccountState::default()).unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_accounts (link_id, user_id, sync_generation, grant_generation, credential_ciphertext, state)
            VALUES ($1, 'macro|owner@example.net', 1, 1, decode('01', 'hex'), $2)
        "#,
        link,
        health,
    ).execute(&pool).await.unwrap();
    let folder = FolderState {
        monitored: true,
        virtual_label: None,
        uid_next: None,
        phantom: None,
        detected_role: None,
        folder: Folder {
            sync_enabled: true,
            id: "inbox".into(),
            parent_id: None,
            name: "INBOX".into(),
            role: FolderRole::Inbox,
            has_children: false,
            total_items: Some(100_000),
        },
        path: "INBOX".into(),
        uid_validity: UidValidity::new(1),
        highest_modseq: Some(ModSeq::new(1).unwrap()),
        messages: None,
        last_full_sync: None,
        full_sync_due: None,
        physical: true,
        progress: Default::default(),
        projection: Default::default(),
        sequence: 0,
        journal: Vec::new(),
    };
    let folder = serde_json::to_value(folder).unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_state_entries (link_id, kind, key, document)
            VALUES ($1, 'folder', 'inbox', $2)
        "#,
        link,
        folder,
    )
    .execute(&pool)
    .await
    .unwrap();
    let message = serde_json::to_value(Message {
        id: "placeholder".into(),
        thread_id: "thread".into(),
        folder_id: "inbox".into(),
        flags: Vec::new(),
        tags: Vec::new(),
        version: "v1".into(),
        mime_base64: String::new(),
        source_complete: false,
        classification: None,
        received_at: Utc::now(),
        size: 10,
        is_sent: false,
        draft_correlation: None,
    })
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_state_entries (link_id, kind, key, folder_id, received_at, document)
        SELECT
            $1,
            'message',
            'm:' || lpad(n::text, 6, '0'),
            'inbox',
            now(),
            jsonb_set($2, '{id}', to_jsonb ('m:' || lpad(n::text, 6, '0')))
        FROM
            generate_series(1, 100000) n
        "#,
        link,
        message,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_message_locations (link_id, folder_id, uid_validity, uid, message_id, fingerprint)
        SELECT
            $1,
            'inbox',
            1,
            n,
            'm:' || lpad(n::text, 6, '0'),
            decode(md5(n::text)||md5(n::text),'hex')
        FROM
            generate_series(1, 100000) n
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("ANALYZE imap_state_entries")
        .execute(&pool)
        .await
        .unwrap();
    let repo = PgRepository::new(pool.clone());
    let binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let (mut loading, staged) = repo.begin_acquisition(binding).await.unwrap();
    let idle = sqlx::query_scalar!(
        r#"SELECT current_setting('idle_in_transaction_session_timeout') AS "timeout!""#
    )
    .fetch_one(&mut *loading)
    .await
    .unwrap();
    drop(staged);
    drop(loading);
    assert_eq!(idle, "4min");
    let full = repo
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    // Sync reads mailbox rows page by page; its acquisition holds folders and drafts only.
    assert!(full.state.messages.is_empty());
    assert!(full.state.locations.is_empty());
    assert_eq!(full.state.folders.len(), 1);
    repo.release(&full).await.unwrap();
    let untouched = sqlx::query_scalar!(
        r#"
        SELECT
            xmin::text
        FROM
            imap_state_entries
        WHERE
            link_id = $1
            AND kind = 'message'
            AND key = 'm:000002'
        "#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut account = repo
        .acquire_scoped(binding, StateSelection::Message("m:000001".into()))
        .await
        .unwrap();
    assert_eq!(account.state.messages.len(), 1);
    assert_eq!(account.state.locations.len(), 1);
    assert_eq!(account.checkpoint.len(), 3);
    account
        .state
        .messages
        .get_mut("m:000001")
        .unwrap()
        .flags
        .push("\\Seen".into());
    repo.save(&mut account).await.unwrap();
    repo.release(&account).await.unwrap();
    let mut health = repo
        .acquire_scoped(binding, StateSelection::Message("m:000001".into()))
        .await
        .unwrap();
    let checkpoint = health.checkpoint.clone();
    health.state.notification_pending = true;
    health
        .state
        .messages
        .get_mut("m:000001")
        .unwrap()
        .flags
        .push("\\Flagged".into());
    repo.save_health(&mut health).await.unwrap();
    assert_eq!(health.checkpoint, checkpoint);
    repo.release(&health).await.unwrap();
    let observed = repo
        .acquire_scoped(binding, StateSelection::Message("m:000001".into()))
        .await
        .unwrap();
    assert!(observed.state.notification_pending);
    assert_eq!(observed.state.messages["m:000001"].flags, vec!["\\Seen"]);
    repo.release(&observed).await.unwrap();
    let still_untouched = sqlx::query_scalar!(
        r#"
        SELECT
            xmin::text
        FROM
            imap_state_entries
        WHERE
            link_id = $1
            AND kind = 'message'
            AND key = 'm:000002'
        "#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(untouched, still_untouched);
    let count = sqlx::query_scalar!(
        r#"
        SELECT
            count(*)
        FROM
            imap_state_entries
        WHERE
            link_id = $1
            AND kind = 'message'
        "#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, Some(100_000));
    let scalar = sqlx::query_scalar!(
        r#"
        SELECT
            state
        FROM
            imap_accounts
        WHERE
            link_id = $1
        "#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(scalar["messages"], serde_json::json!({}));
    let page = repo
        .acquire_scoped(
            binding,
            StateSelection::Changes {
                folder: "inbox".into(),
                after: Some("m:050000".into()),
                sequence: 0,
            },
        )
        .await
        .unwrap();
    assert_eq!(page.state.locations.len(), 501);
    assert!(page.state.messages.is_empty());
    repo.release(&page).await.unwrap();
    let recent = repo
        .acquire_scoped(binding, StateSelection::Recent(100))
        .await
        .unwrap();
    assert_eq!(recent.state.messages.len(), 100);
    assert_eq!(recent.state.locations.len(), 100);
    repo.release(&recent).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn sync_loads_draft_metadata_and_retires_only_the_confirmed_frozen_submission(pool: PgPool) {
    schema(&pool).await;
    let link = Uuid::now_v7();
    sqlx::query!("INSERT INTO email_links (id,macro_id,provider) VALUES ($1,'macro|owner@example.net','IMAP')",link)
        .execute(&pool).await.unwrap();
    let health = serde_json::to_value(AccountState::default()).unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_accounts (link_id, user_id, sync_generation, grant_generation, credential_ciphertext, state)
            VALUES ($1, 'macro|owner@example.net', 1, 1, decode('01', 'hex'), $2)
        "#,
        link,
        health,
    ).execute(&pool).await.unwrap();
    let binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let repository = PgRepository::new(pool.clone());
    let mut draft_account = repository.acquire(binding).await.unwrap();
    let frozen = |message_id: &str| serde_json::json!({"message_id": message_id, "attachments": [vec![1_u8; 256 * 1024]]});
    let bytes = frozen("other@example.net");
    for (id, message_id) in [
        ("m:one", "one@example.net"),
        ("m:other", "other@example.net"),
    ] {
        draft_account.state.drafts.insert(
            id.into(),
            DraftState {
                draft: Draft {
                    id: id.into(),
                    conversation_id: "t:one".into(),
                    version: "v1".into(),
                    is_draft: false,
                    app_revision: 1,
                    content_fingerprint: "fixture".into(),
                },
                input: DraftInput {
                    correlation: Uuid::now_v7(),
                    revision: 1,
                    reply_to: None,
                    content: serde_json::json!({"message_id": message_id}),
                },
                attachments: Default::default(),
                submission: Some(SubmissionOutcome::Accepted),
                sent_copy_pending: true,
                sent_copy_attempted: false,
                sent_projection_pending: false,
                frozen_content: Some(frozen(message_id)),
                answered_pending: false,
            },
        );
    }
    let mut unsent = draft_account.state.drafts["m:one"].clone();
    unsent.draft.id = "m:unsent".into();
    unsent.draft.is_draft = true;
    unsent.submission = None;
    unsent.frozen_content = None;
    unsent.sent_copy_pending = false;
    unsent.input.content = serde_json::json!({
        "message_id": "unsent@example.net",
        "body_html": "body".repeat(64 * 1024),
    });
    let unsent_content = unsent.input.content.clone();
    draft_account.state.drafts.insert("m:unsent".into(), unsent);
    let raw_mime = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        vec![b'x'; 256 * 1024],
    );
    draft_account.state.messages.insert(
        "m:one".into(),
        Message {
            id: "m:one".into(),
            thread_id: "t:one".into(),
            folder_id: "virtual:sent".into(),
            flags: vec![],
            tags: vec![],
            version: "v1".into(),
            mime_base64: raw_mime.clone(),
            source_complete: true,
            size: 256 * 1024,
            received_at: Utc::now(),
            is_sent: true,
            draft_correlation: Some(Uuid::now_v7()),
            classification: None,
        },
    );
    repository.save(&mut draft_account).await.unwrap();
    repository.release(&draft_account).await.unwrap();
    let read = repository
        .read_scoped(binding, StateSelection::Message("m:one".into()))
        .await
        .unwrap();
    assert_eq!(read.state.messages["m:one"].mime_base64, raw_mime);

    let mut sync = repository
        .acquire_scoped(binding, StateSelection::Sync)
        .await
        .unwrap();
    // Sync loads only accepted drafts with post-send effects pending, as Message-IDs.
    assert_eq!(
        sync.state
            .drafts
            .keys()
            .map(MessageId::as_str)
            .collect::<Vec<_>>(),
        ["m:one", "m:other"]
    );
    assert!(
        sync.state
            .drafts
            .values()
            .all(|draft| draft.frozen_content.is_none())
    );
    assert!(
        sync.state.messages.is_empty(),
        "sync reads messages page by page"
    );
    let found = repository
        .sent_drafts(
            &sync,
            &[
                "one@example.net".to_owned(),
                "unsent@example.net".to_owned(),
            ],
        )
        .await
        .unwrap();
    assert_eq!(found.len(), 2);
    let (unsent_key, unsent_projection) = &found["unsent@example.net"];
    assert_eq!(unsent_key, "m:unsent");
    assert!(unsent_projection.input.content.get("body_html").is_none());
    assert_eq!(
        unsent_projection.input.content,
        serde_json::json!({"message_id": "unsent@example.net"}),
    );
    assert!(
        found
            .values()
            .all(|(_, draft)| draft.frozen_content.is_none())
    );
    assert_eq!(
        repository
            .frozen_submission(&sync, &MessageId::from("m:one"))
            .await
            .unwrap(),
        Some(frozen("one@example.net"))
    );
    let mut accepted = found["one@example.net"].1.clone();
    accepted.sent_copy_pending = false;
    // A metadata-only write must not replace the stored draft content.
    let mut unsent = unsent_projection.clone();
    unsent.answered_pending = true;
    // The provider's Sent copy replaces the app-sent fallback.
    let mut sent = read.state.messages["m:one"].clone();
    sent.source_complete = false;
    sent.mime_base64 = "aGVhZGVy".into();
    repository
        .apply(
            &mut sync,
            PageCommit {
                messages: [(sent.id.clone(), sent)].into_iter().collect(),
                drafts: [
                    (MessageId::from("m:one"), accepted),
                    (MessageId::from("m:unsent"), unsent),
                ]
                .into_iter()
                .collect(),
                ..PageCommit::default()
            },
            Utc::now(),
        )
        .await
        .unwrap();
    assert!(
        repository
            .frozen_submission(&sync, &MessageId::from("m:one"))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        repository
            .frozen_submission(&sync, &MessageId::from("m:other"))
            .await
            .unwrap(),
        Some(bytes)
    );
    repository.release(&sync).await.unwrap();
    let unsent = repository
        .read_scoped(
            binding,
            StateSelection::Draft {
                id: "m:unsent".into(),
                reply_to: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        unsent.state.drafts["m:unsent"].input.content,
        unsent_content
    );
    assert!(unsent.state.drafts["m:unsent"].answered_pending);
    let source_count = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM imap_state_entries
           WHERE link_id = $1 AND kind = 'sent_source'"#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(source_count, 0);
}

#[sqlx::test(migrations = false)]
async fn owner_settings_survive_refusal_and_reconnect_fences_stale_edit(pool: PgPool) {
    use imap_engine_core::account_settings::{SettingsRepository, UpdateFolderSettings};
    schema(&pool).await;
    let repo = PgRepository::new(pool.clone());
    let link = Uuid::now_v7();
    let mut binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, provider)
            VALUES ($1, 'settings-owner', 'IMAP')
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    async fn promote(repo: &PgRepository, b: Binding) {
        let v = Uuid::now_v7();
        repo.put_verification(VerifiedAccount {
            verification: Verification {
                id: v,
                expires_at: Utc::now() + Duration::minutes(15),
            },
            user_id: "settings-owner".into(),
            ciphertext: vec![2],
            consumed_by: None,
        })
        .await
        .unwrap();
        repo.connect(b, "settings-owner", Some(vec![3]), v)
            .await
            .unwrap();
    }
    promote(&repo, binding).await;
    let mut limited = repo.acquire(binding).await.unwrap();
    limited.state.unreadable_messages = 6;
    repo.save_health(&mut limited).await.unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_state_entries (link_id, kind, key, document)
        SELECT
            $1,
            'folder',
            n::text,
            jsonb_build_object(
                'folder', jsonb_build_object(
                    'id', n::text,
                    'name', n::text,
                    'role', 'other',
                    'hasChildren', false
                ),
                'monitored', n <= 200
            )
        FROM
            generate_series(1, 240) n
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let catalog = repo.folders(binding).await.unwrap();
    assert_eq!(catalog.len(), 240);
    assert_eq!(catalog.iter().filter(|entry| entry.monitored).count(), 200);
    let prefs = UpdateFolderSettings {
        expected_revision: 0,
        role_overrides: Default::default(),
        excluded_folder_ids: Default::default(),
    };
    assert_eq!(repo.update(binding, &prefs).await.unwrap(), 1);
    assert_eq!(repo.save_health(&mut limited).await, Err(Error::Conflict));
    repo.release(&limited).await.unwrap();
    let state = sqlx::query_scalar!(
        r#"
        SELECT
            state
        FROM
            imap_accounts
        WHERE
            link_id = $1
        "#,
        link,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let state: AccountState = serde_json::from_value(state).unwrap();
    assert_eq!(state.unreadable_messages, 6);
    assert!(matches!(
        repo.update(binding, &prefs).await,
        Err(Error::Conflict)
    ));
    sqlx::query!(
        r#"
        UPDATE
            email_links
        SET
            needs_reauth = true
        WHERE
            id = $1
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(repo.credentials(binding).await.is_err());
    assert_eq!(
        repo.credentials_for_settings(binding).await.unwrap().0,
        "settings-owner"
    );
    binding.sync_generation = SyncGeneration::new(2);
    binding.grant_generation = GrantGeneration::new(2);
    promote(&repo, binding).await;
    sqlx::query!(
        r#"
        UPDATE
            email_links
        SET
            sync_generation = 2,
            grant_generation = 2,
            needs_reauth = false
        WHERE
            id = $1
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(repo.preferences(binding).await.unwrap().revision, 2);
    assert!(matches!(
        repo.update(
            binding,
            &UpdateFolderSettings {
                expected_revision: 1,
                ..prefs
            }
        )
        .await,
        Err(Error::Conflict)
    ));
}

#[sqlx::test(migrations = false)]
async fn a_health_write_checks_its_lease_when_it_writes_not_when_its_transaction_began(
    pool: PgPool,
) {
    schema(&pool).await;
    let repo = PgRepository::new(pool.clone());
    let link = Uuid::now_v7();
    let binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, provider)
            VALUES ($1, 'lease-owner', 'IMAP')
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let v = Uuid::now_v7();
    repo.put_verification(VerifiedAccount {
        verification: Verification {
            id: v,
            expires_at: Utc::now() + Duration::minutes(15),
        },
        user_id: "lease-owner".into(),
        ciphertext: vec![2],
        consumed_by: None,
    })
    .await
    .unwrap();
    repo.connect(binding, "lease-owner", Some(vec![3]), v)
        .await
        .unwrap();
    let account = repo.acquire(binding).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query_scalar!(r#"SELECT now() AS "started!""#)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    // The lease ends after this transaction began but before its write.
    sqlx::query!(
        r#"
        UPDATE imap_accounts
        SET lease_until = clock_timestamp()
        WHERE link_id = $1
        "#,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        PgRepository::write_health(&mut tx, &account).await,
        Err(Error::Conflict)
    );
}

#[sqlx::test(migrations = false)]
async fn replicas_preserve_full_owned_capacity_and_only_fill_unowned_slots(pool: PgPool) {
    schema(&pool).await;
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, provider)
        SELECT
            md5('capacity-' || n)::uuid,
            'macro|owner@example.net',
            'IMAP'
        FROM
            generate_series(1, 2101) n
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = serde_json::to_value(AccountState::default()).unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_accounts (link_id, user_id, sync_generation, grant_generation, credential_ciphertext, state)
        SELECT
            id,
            macro_id,
            1,
            1,
            decode('01', 'hex'),
            $1
        FROM
            email_links
        "#,
        state,
    ).execute(&pool).await.unwrap();
    let repo = PgRepository::new(pool.clone());
    let first = repo.bindings(2000, &[]).await.unwrap();
    assert_eq!(first.len(), 2000);
    let first_ids = first.iter().map(|b| b.link_id).collect::<Vec<_>>();
    let owner = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO imap_account_owners (link_id, owner_id, sync_generation, grant_generation, lease_until)
        SELECT
            link_id,
            $2,
            sync_generation,
            grant_generation,
            now() + interval '5 minutes'
        FROM
            imap_accounts
        WHERE
            link_id = ANY ($1)
        "#,
        &first_ids,
        owner,
    ).execute(&pool).await.unwrap();
    sqlx::query!(
        r#"
        UPDATE
            imap_accounts
        SET
            updated_at = now() + interval '1 hour'
        WHERE
            link_id = ANY ($1)
        "#,
        &first_ids,
    )
    .execute(&pool)
    .await
    .unwrap();
    let retained = repo.bindings(2000, &first_ids).await.unwrap();
    assert_eq!(
        retained
            .iter()
            .map(|b| b.link_id)
            .collect::<std::collections::BTreeSet<_>>(),
        first_ids.iter().copied().collect(),
        "successful sync timestamps must not rotate healthy owned actors out"
    );
    let second = repo.bindings(2000, &[]).await.unwrap();
    assert_eq!(second.len(), 101);
    assert!(second.iter().all(|b| !first_ids.contains(&b.link_id)));
    let second_ids = second.iter().map(|b| b.link_id).collect::<Vec<_>>();
    let second_owner = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO imap_account_owners (link_id, owner_id, sync_generation, grant_generation, lease_until)
        SELECT
            link_id,
            $2,
            sync_generation,
            grant_generation,
            now() + interval '5 minutes'
        FROM
            imap_accounts
        WHERE
            link_id = ANY ($1)
        "#,
        &second_ids,
        second_owner,
    ).execute(&pool).await.unwrap();
    assert!(repo.bindings(2000, &[]).await.unwrap().is_empty());
    let changed = first[0].link_id;
    sqlx::query!(
        r#"
        UPDATE
            email_links
        SET
            sync_generation = 2,
            grant_generation = 2
        WHERE
            id = $1
        "#,
        changed,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        UPDATE
            imap_accounts
        SET
            sync_generation = 2,
            grant_generation = 2
        WHERE
            link_id = $1
        "#,
        changed,
    )
    .execute(&pool)
    .await
    .unwrap();
    let refreshed = repo.bindings(2000, &first_ids).await.unwrap();
    assert!(
        refreshed.iter().any(|b| b.link_id == changed
            && b.sync_generation == SyncGeneration::new(2)
            && b.grant_generation == GrantGeneration::new(2)),
        "the scheduler must receive the successor binding so it cancels the old generation"
    );
    let expired = first[1];
    sqlx::query!(
        r#"
        UPDATE
            imap_account_owners
        SET
            lease_until = now() - interval '1 second'
        WHERE
            link_id = $1
        "#,
        expired.link_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let refill = repo.bindings(2000, &second_ids).await.unwrap();
    assert_eq!(refill.len(), 102);
    assert!(refill.iter().any(|b| b.link_id == expired.link_id));
    assert!(repo.claim_owner(expired, second_owner).await.unwrap());
}
