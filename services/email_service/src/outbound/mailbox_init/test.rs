use super::*;
use email_core::inbox_link_completion::LinkCompletionToken;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

#[derive(Clone)]
struct Grants(VerifiedMailboxGrant);
impl CompletedMailboxGrantSource for Grants {
    async fn completed_grant(
        &self,
        _: Uuid,
        owner: Uuid,
    ) -> Result<VerifiedMailboxGrant, InitializationError> {
        if owner != self.0.owner {
            return Err(InitializationError::InvalidAttempt);
        }
        Ok(self.0.clone())
    }
}

async fn actor(db: &PgPool, email: &str) -> (Uuid, MacroUserIdStr<'static>) {
    let id = macro_uuid::generate_uuid_v7();
    let macro_id = MacroUserIdStr::try_from(format!("macro|{email}")).unwrap();
    sqlx::query!(
        "INSERT INTO macro_user (id,username,email,stripe_customer_id) VALUES ($1,$2,$3,$4)",
        id,
        macro_id.as_ref(),
        email,
        format!("cus_{id}")
    )
    .execute(db)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id,email,macro_user_id) VALUES ($1,$2,$3)"#,
        macro_id.as_ref(),
        email,
        id
    )
    .execute(db)
    .await
    .unwrap();
    (id, macro_id)
}

/// An attempt the provider callback completed, as the browser that consented
/// presents it.
async fn attempt(db: &PgPool, actor: (Uuid, MacroUserIdStr<'static>)) -> InitializeMailbox {
    let id = macro_uuid::generate_uuid_v7();
    let completion = LinkCompletionToken::generate();
    let digest = completion.digest();
    sqlx::query!("INSERT INTO in_progress_user_link (id,macro_user_id,email_provider,linked_email,completion_digest) VALUES ($1,$2,'OUTLOOK','mailbox@example.com',$3)",id,actor.0,digest.as_bytes().as_slice())
        .execute(db).await.unwrap();
    InitializeMailbox {
        attempt: id,
        actor: actor.1,
        actor_fusion_id: actor.0,
        completion: Some(completion),
        force_share: false,
    }
}

fn grant(owner: Uuid) -> VerifiedMailboxGrant {
    VerifiedMailboxGrant {
        scopes: vec![
            "User.Read".into(),
            "Mail.ReadWrite".into(),
            "Mail.Send".into(),
        ],
        calendar_requested: false,
        id: macro_uuid::generate_uuid_v7(),
        generation: 1,
        owner,
        email: "mailbox@example.com".into(),
        tenant_id: "tenant".into(),
        mailbox_id: "mailbox".into(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn initialization_is_atomic_idempotent_and_seeds_independent_provider_streams(db: PgPool) {
    let actor = actor(&db, "owner@example.com").await;
    let request = attempt(&db, actor.clone()).await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(actor.0)),
    );
    let link = service.initialize(request.clone()).await.unwrap();
    assert!(service.recognizes(&request).await.unwrap());
    assert_eq!(service.initialize(request.clone()).await.unwrap(), link);
    let row = sqlx::query!("SELECT provider::text AS provider,grant_generation,provider_mailbox_id FROM email_links WHERE id = $1",link).fetch_one(&db).await.unwrap();
    assert_eq!(row.provider.as_deref(), Some("OUTLOOK"));
    assert_eq!(row.grant_generation, 1);
    assert_eq!(row.provider_mailbox_id.as_deref(), Some("mailbox"));
    let streams = sqlx::query!(
        "SELECT kind FROM email_sync_streams WHERE link_id = $1 ORDER BY kind",
        link
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        streams
            .iter()
            .map(|stream| stream.kind.as_str())
            .collect::<Vec<_>>(),
        vec!["contacts_catalog", "contacts_profile", "folder_catalog"]
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_projection_outbox WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(1)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM in_progress_user_link WHERE id = $1",
            request.attempt
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn shared_promotion_keeps_one_inbox_and_both_scoped_access_edges(db: PgPool) {
    let first = actor(&db, "first@example.com").await;
    let second = actor(&db, "second@example.com").await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(first.0)),
    );
    let link = service
        .initialize(attempt(&db, first.clone()).await)
        .await
        .unwrap();
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(second.0)),
    );
    let mut request = attempt(&db, second.clone()).await;
    assert!(matches!(
        service.initialize(request.clone()).await,
        Err(InitializationError::SharingConfirmation { .. })
    ));
    request.force_share = true;
    assert_eq!(service.initialize(request).await.unwrap(), link);
    let row = sqlx::query!(
        "SELECT macro_id,fusionauth_user_id,sync_generation FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(row.macro_id, "macro|mailbox@example.com");
    assert_eq!(row.fusionauth_user_id, second.0.to_string());
    assert_eq!(row.sync_generation, 2);
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM email_links")
            .fetch_one(&db)
            .await
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM macro_user_links WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(2)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn wrong_actor_and_changed_snapshot_cannot_consume_an_attempt(db: PgPool) {
    let owner = actor(&db, "owner@example.com").await;
    let other = actor(&db, "other@example.com").await;
    let mut request = attempt(&db, owner.clone()).await;
    let grants = grant(owner.0);
    let repo = PgMailboxInitialization(db.clone());
    let before = repo.inspect(&request, &grants).await.unwrap();
    request.actor = other.1;
    request.actor_fusion_id = other.0;
    assert!(matches!(
        repo.commit(
            &request,
            &grants,
            &before,
            InitializationDecision::Create {
                owner: owner.1.clone()
            }
        )
        .await,
        Err(InitializationError::Changed)
    ));
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM email_links")
            .fetch_one(&db)
            .await
            .unwrap(),
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM in_progress_user_link WHERE id = $1",
            request.attempt
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(1)
    );
}

/// The initiating account finishes an Outlook connect only with the token its
/// callback gave the browser that consented; a consent link sent to someone
/// else hands their mailbox to no one.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_the_consenting_browsers_token_finishes_an_outlook_attempt(db: PgPool) {
    let owner = actor(&db, "owner@example.com").await;
    let request = attempt(&db, owner.clone()).await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    );
    let presented = [
        None,
        Some(LinkCompletionToken::generate()),
        request.completion.clone(),
    ];
    let [missing, wrong, consenting] = presented;
    for completion in [missing, wrong] {
        let refused = InitializeMailbox {
            completion,
            ..request.clone()
        };
        assert!(matches!(
            service.initialize(refused).await,
            Err(InitializationError::InvalidAttempt)
        ));
    }
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM email_links")
            .fetch_one(&db)
            .await
            .unwrap(),
        Some(0)
    );

    let unfinished = attempt(&db, owner.clone()).await;
    sqlx::query!(
        "UPDATE in_progress_user_link SET completion_digest = NULL WHERE id = $1",
        unfinished.attempt
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(matches!(
        service.initialize(unfinished).await,
        Err(InitializationError::InvalidAttempt)
    ));

    let link = service
        .initialize(InitializeMailbox {
            completion: consenting,
            ..request.clone()
        })
        .await
        .unwrap();
    // The receipt answers a retry once the attempt itself is gone.
    assert_eq!(
        service
            .initialize(InitializeMailbox {
                completion: None,
                ..request
            })
            .await
            .unwrap(),
        link
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mixed_provider_connection_limit_is_rechecked_without_blocking_reconnect(db: PgPool) {
    let owner = actor(&db, "limit@example.com").await;
    let req = attempt(&db, owner.clone()).await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    );
    let outlook = service.initialize(req.clone()).await.unwrap();
    let gmail = Uuid::now_v7();
    sqlx::query!("INSERT INTO email_links(id,macro_id,fusionauth_user_id,email_address,provider) VALUES($1,$2,$3,'other@example.com','GMAIL')",gmail,owner.1.as_ref(),owner.0.to_string()).execute(&db).await.unwrap();
    let reconnect = attempt(&db, owner.clone()).await;
    assert_eq!(service.initialize(reconnect).await.unwrap(), outlook);
    let req = attempt(&db, owner.clone()).await;
    let mut third = grant(owner.0);
    third.email = "third@example.com".into();
    third.mailbox_id = "third".into();
    let service =
        MailboxInitializationService::new(PgMailboxInitialization(db.clone()), Grants(third));
    assert!(matches!(
        service.initialize(req).await,
        Err(InitializationError::PaymentRequired)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn gmail_reservation_counts_outlook_and_allows_only_verified_reconnect(db: PgPool) {
    let owner = actor(&db, "gmail-limit@example.com").await;
    for (address, provider) in [
        ("gmail@example.com", "GMAIL"),
        ("outlook@example.com", "OUTLOOK"),
    ] {
        sqlx::query!("INSERT INTO email_links(id,macro_id,fusionauth_user_id,email_address,provider) VALUES($1,$2,$3,$4,$5::text::email_user_provider_enum)",Uuid::now_v7(),owner.1.as_ref(),owner.0.to_string(),address,provider).execute(&db).await.unwrap();
    }
    let admission =
        email_core::inbox_entitlement::InboxConnectionService(email_outbound::EmailPgRepo::new(
            db.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
        ));
    let gmail =
        sqlx::query_scalar!("SELECT id FROM email_links WHERE email_address='gmail@example.com'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(
        admission
            .permits_connection(
                owner.1.clone(),
                false,
                email_core::models::UserProvider::Gmail,
                Some(gmail)
            )
            .await
            .unwrap()
    );
    assert!(
        !admission
            .permits_connection(
                owner.1.clone(),
                false,
                email_core::models::UserProvider::Outlook,
                Some(gmail)
            )
            .await
            .unwrap()
    );
    assert!(
        !admission
            .permits_connection(
                owner.1.clone(),
                false,
                email_core::models::UserProvider::Gmail,
                Some(Uuid::now_v7())
            )
            .await
            .unwrap()
    );
    let mut tx = db.begin().await.unwrap();
    assert!(matches!(
        lock_gmail_connection(&mut tx, owner.1.as_ref(), "third@example.com").await,
        Err(InitializationError::PaymentRequired)
    ));
    assert!(matches!(
        lock_gmail_connection(&mut tx, owner.1.as_ref(), "outlook@example.com").await,
        Err(InitializationError::IdentityConflict)
    ));
    lock_gmail_connection(&mut tx, owner.1.as_ref(), "GMAIL@example.com")
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admission_pause_rejects_new_mailbox_but_preserves_reconnect(db: PgPool) {
    let owner = actor(&db, "pause@example.com").await;
    let request = attempt(&db, owner.clone()).await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    )
    .with_connections_enabled(false);
    assert!(matches!(
        service.initialize(request.clone()).await,
        Err(InitializationError::Unavailable)
    ));
    let enabled = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    );
    let link = enabled.initialize(request).await.unwrap();
    assert_eq!(
        service
            .initialize(attempt(&db, owner.clone()).await)
            .await
            .unwrap(),
        link
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reconnect_resumes_organization_commands_under_the_new_grant(db: PgPool) {
    use email_core::{
        mailbox::{SyncClaim, commands::MailboxCommandRepository},
        models::mailbox_action::{MailboxAction, MailboxActionTarget, PendingMailboxState},
        ports::EmailRepo,
    };
    let owner = actor(&db, "resume@example.com").await;
    let link = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    )
    .initialize(attempt(&db, owner.clone()).await)
    .await
    .unwrap();
    let (thread, message, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query!(
        "INSERT INTO email_threads(id,link_id) VALUES($1,$2)",
        thread,
        link
    )
    .execute(&db)
    .await
    .unwrap();
    for (id, provider_id) in [(message, "outlook-message"), (other, "outlook-other")] {
        sqlx::query!(
            "INSERT INTO email_messages(id,link_id,thread_id,provider_id) VALUES($1,$2,$3,$4)",
            id,
            link,
            thread,
            provider_id
        )
        .execute(&db)
        .await
        .unwrap();
    }
    let target_for = |message_id, provider_id: &str, is_read| MailboxActionTarget {
        message_id,
        provider_id: Some(provider_id.into()),
        pending: PendingMailboxState {
            is_read: Some(is_read),
            ..Default::default()
        },
    };
    let target = |is_read| target_for(message, "outlook-message", is_read);
    let repo = email_outbound::EmailPgRepo::new(
        db.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(db.clone())),
    );
    let retrying = repo
        .enqueue_mailbox_action(
            link,
            owner.1.clone(),
            &MailboxAction::Read(true),
            &[target(true)],
        )
        .await
        .unwrap();
    let queued = repo
        .enqueue_mailbox_action(
            link,
            owner.1.clone(),
            &MailboxAction::Read(false),
            &[target(false)],
        )
        .await
        .unwrap();
    let sync = email_outbound::mailbox_pg::PgMailboxSync::new(
        db.clone(),
        email_core::models::UserProvider::Outlook,
    );
    let SyncClaim::Acquired(lease) = sync.claim_command(Uuid::now_v7()).await.unwrap() else {
        panic!("expected the queued command to be claimed");
    };
    assert_eq!(lease.id, retrying);
    // An authorization failure releases the lease for a later retry.
    sync.release_command(&lease, 300).await.unwrap();
    let confirming = repo
        .enqueue_mailbox_action(
            link,
            owner.1.clone(),
            &MailboxAction::Read(true),
            &[target_for(other, "outlook-other", true)],
        )
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE email_mailbox_commands SET status = 'confirming' WHERE id = $1",
        confirming
    )
    .execute(&db)
    .await
    .unwrap();

    MailboxInitializationService::new(PgMailboxInitialization(db.clone()), Grants(grant(owner.0)))
        .initialize(attempt(&db, owner.clone()).await)
        .await
        .unwrap();
    let generation = sqlx::query_scalar!(
        "SELECT sync_generation FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(generation, lease.mailbox.sync_generation + 1);
    let commands = sqlx::query!(
        "SELECT id,status,generation FROM email_mailbox_commands WHERE link_id = $1 ORDER BY accepted_order",
        link
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        commands
            .iter()
            .map(|c| (c.id, c.status.as_str(), c.generation))
            .collect::<Vec<_>>(),
        vec![
            (retrying, "pending", generation),
            (queued, "pending", generation),
            (confirming, "pending", generation)
        ]
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT command_id FROM email_pending_mailbox_state WHERE message_id = $1",
            message
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        queued,
        "the newest accepted intent stays visible across the reconnect"
    );
    let mut resumed = Vec::new();
    for _ in 0..2 {
        let SyncClaim::Acquired(lease) = sync.claim_command(Uuid::now_v7()).await.unwrap() else {
            panic!("expected the resumed command to be claimed");
        };
        resumed.push((lease.id, lease.mailbox.sync_generation));
    }
    resumed.sort();
    let mut expected = vec![(retrying, generation), (confirming, generation)];
    expected.sort();
    assert_eq!(
        resumed, expected,
        "a confirming command resumes instead of blocking later commands"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reconnect_deletes_the_superseded_generations_sync_work(db: PgPool) {
    let owner = actor(&db, "superseded@example.com").await;
    let link = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    )
    .initialize(attempt(&db, owner.clone()).await)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_sync_streams(id,link_id,generation,kind,scope_id) VALUES ($1,$2,1,'mail_folder','inbox')",
        Uuid::now_v7(),
        link
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_message_reconciliation(link_id,generation,provider_id,is_import) VALUES ($1,1,'queued',true)",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    // The old grant's subscription upkeep had been failing.
    sqlx::query!(
        "UPDATE email_mailbox_watch_work SET failures = 7, next_run_at = now() + interval '12 hours' WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    // And discovery had found no mailbox for the account.
    sqlx::query!(
        "UPDATE email_links SET mailbox_unavailable_at = now() WHERE id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();

    MailboxInitializationService::new(PgMailboxInitialization(db.clone()), Grants(grant(owner.0)))
        .initialize(attempt(&db, owner.clone()).await)
        .await
        .unwrap();

    let upkeep = sqlx::query!(
        r#"SELECT failures, next_run_at <= now() AS "due!" FROM email_mailbox_watch_work WHERE link_id = $1"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        (upkeep.failures, upkeep.due),
        (0, true),
        "a reconnect retries the subscription at once, with its failures forgotten"
    );
    let marked = sqlx::query_scalar!(
        r#"SELECT mailbox_unavailable_at IS NOT NULL AS "marked!" FROM email_links WHERE id = $1"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!marked, "a reconnect syncs the account's mailbox again");

    let streams = sqlx::query!(
        "SELECT generation,kind FROM email_sync_streams WHERE link_id = $1 ORDER BY kind",
        link
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        streams
            .iter()
            .map(|s| (s.generation, s.kind.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (2, "contacts_catalog"),
            (2, "contacts_profile"),
            (2, "folder_catalog")
        ],
        "the new generation re-enumerates folders from its own catalog"
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_message_reconciliation WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_gmail_and_outlook_connections_share_one_remaining_free_slot(db: PgPool) {
    let owner = actor(&db, "concurrent-limit@example.com").await;
    sqlx::query!("INSERT INTO email_links(id,macro_id,fusionauth_user_id,email_address,provider) VALUES($1,$2,$3,'first@gmail.example','GMAIL')",Uuid::new_v4(),owner.1.as_ref(),owner.0.to_string()).execute(&db).await.unwrap();
    let request = attempt(&db, owner.clone()).await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    );
    let gmail = async {
        let mut tx = db.begin().await.map_err(unavailable)?;
        lock_gmail_connection(&mut tx, owner.1.as_ref(), "second@gmail.example").await?;
        let id = Uuid::new_v4();
        sqlx::query!("INSERT INTO email_links(id,macro_id,fusionauth_user_id,email_address,provider) VALUES($1,$2,$3,'second@gmail.example','GMAIL')",id,owner.1.as_ref(),owner.0.to_string()).execute(&mut *tx).await.map_err(unavailable)?;
        tx.commit().await.map_err(unavailable)?;
        Ok::<_, InitializationError>(id)
    };
    let (gmail, outlook) = tokio::join!(gmail, service.initialize(request));
    assert_ne!(gmail.is_ok(), outlook.is_ok());
    let failure = gmail.err().or(outlook.err()).unwrap();
    assert!(matches!(failure, InitializationError::PaymentRequired));
    let count=sqlx::query_scalar!("SELECT count(*) FROM email_links l WHERE l.macro_id=$1 OR EXISTS(SELECT 1 FROM macro_user_links a WHERE a.link_id=l.id AND a.primary_macro_id=$1)",owner.1.as_ref()).fetch_one(&db).await.unwrap();
    assert_eq!(count, Some(2));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_addresss_own_account_takes_over_the_inbox_another_account_added(db: PgPool) {
    let first = actor(&db, "first@example.com").await;
    let link = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(first.0)),
    )
    .initialize(attempt(&db, first.clone()).await)
    .await
    .unwrap();
    // The address gets its own account only after another account added it.
    let mailbox = actor(&db, "mailbox@example.com").await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(mailbox.0)),
    );
    assert_eq!(
        service
            .initialize(attempt(&db, mailbox.clone()).await)
            .await
            .unwrap(),
        link
    );
    let row = sqlx::query!(
        "SELECT macro_id,fusionauth_user_id,is_primary,sync_generation FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(row.macro_id, mailbox.1.as_ref());
    assert_eq!(row.fusionauth_user_id, mailbox.0.to_string());
    assert!(row.is_primary);
    assert_eq!(row.sync_generation, 2);
    let edges = sqlx::query!(
        "SELECT primary_macro_id,child_macro_id FROM macro_user_links WHERE link_id = $1",
        link
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        edges
            .iter()
            .map(|edge| (edge.primary_macro_id.as_str(), edge.child_macro_id.as_str()))
            .collect::<Vec<_>>(),
        vec![(first.1.as_ref(), mailbox.1.as_ref())],
        "the account that added the inbox keeps it"
    );
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM promoted_shared_mailboxes")
            .fetch_one(&db)
            .await
            .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_inbox_left_by_a_deleted_account_connects_without_sharing(db: PgPool) {
    let first = actor(&db, "first@example.com").await;
    let link = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(first.0)),
    )
    .initialize(attempt(&db, first.clone()).await)
    .await
    .unwrap();
    // Account deletion removes the profile at once and its inboxes later.
    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, first.1.as_ref())
        .execute(&db)
        .await
        .unwrap();
    let second = actor(&db, "second@example.com").await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(second.0)),
    );
    assert_eq!(
        service
            .initialize(attempt(&db, second.clone()).await)
            .await
            .unwrap(),
        link
    );
    assert_eq!(
        sqlx::query_scalar!("SELECT macro_id FROM email_links WHERE id = $1", link)
            .fetch_one(&db)
            .await
            .unwrap(),
        second.1.as_ref()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_promotion_whose_owner_account_disappears_is_retried_not_failed(db: PgPool) {
    let first = actor(&db, "first@example.com").await;
    let link = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(first.0)),
    )
    .initialize(attempt(&db, first.clone()).await)
    .await
    .unwrap();
    let second = actor(&db, "second@example.com").await;
    let mut request = attempt(&db, second.clone()).await;
    request.force_share = true;
    let grants = grant(second.0);
    let repo = PgMailboxInitialization(db.clone());
    let before = repo.inspect(&request, &grants).await.unwrap();
    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, first.1.as_ref())
        .execute(&db)
        .await
        .unwrap();
    assert!(matches!(
        repo.commit(&request, &grants, &before, InitializationDecision::Promote)
            .await,
        Err(InitializationError::Changed)
    ));
    let service = MailboxInitializationService::new(repo, Grants(grants));
    assert_eq!(service.initialize(request).await.unwrap(), link);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_inbox_being_removed_asks_to_wait_for_its_removal(db: PgPool) {
    let owner = actor(&db, "owner@example.com").await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(owner.0)),
    );
    let link = service
        .initialize(attempt(&db, owner.clone()).await)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE email_links SET disconnect_requested_at = now() WHERE id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(matches!(
        service.initialize(attempt(&db, owner.clone()).await).await,
        Err(InitializationError::InboxBeingRemoved)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reconnect_with_the_same_grant_makes_the_work_a_missing_mailbox_held_due(db: PgPool) {
    let owner = actor(&db, "unlicensed@example.com").await;
    let same = grant(owner.0);
    let link = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(same.clone()),
    )
    .initialize(attempt(&db, owner.clone()).await)
    .await
    .unwrap();
    // Discovery found no mailbox: the link is marked, its next probe is
    // hours away, and the work the mark held was backed off before it.
    sqlx::query!(
        "UPDATE email_links SET mailbox_unavailable_at = now() - interval '1 day' WHERE id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE email_sync_streams SET next_run_at = now() + interval '12 hours' WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE email_mailbox_watch_work SET next_run_at = now() + interval '12 hours', failures = 4 WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();

    MailboxInitializationService::new(PgMailboxInitialization(db.clone()), Grants(same))
        .initialize(attempt(&db, owner.clone()).await)
        .await
        .unwrap();

    let state = sqlx::query!(
        r#"SELECT l.sync_generation, l.mailbox_unavailable_at IS NULL AS "cleared!",
            bool_and(s.next_run_at <= now()) AS "streams_due!"
        FROM email_links l JOIN email_sync_streams s ON s.link_id = l.id
        WHERE l.id = $1 GROUP BY l.id"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        state.sync_generation, 1,
        "the same grant starts no new generation"
    );
    assert!(state.cleared);
    assert!(state.streams_due, "discovery and the rest run at once");
    let upkeep = sqlx::query!(
        r#"SELECT failures, next_run_at <= now() AS "due!" FROM email_mailbox_watch_work WHERE link_id = $1"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((upkeep.failures, upkeep.due), (0, true));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reconnect_behind_a_population_is_busy_and_keeps_its_attempt(db: PgPool) {
    let actor = actor(&db, "owner@example.com").await;
    let service = MailboxInitializationService::new(
        PgMailboxInitialization(db.clone()),
        Grants(grant(actor.0)),
    );
    let link = service
        .initialize(attempt(&db, actor.clone()).await)
        .await
        .unwrap();
    let again = attempt(&db, actor.clone()).await;

    // A CRM contact population holds the link this way for its whole transaction.
    let mut population = db.begin().await.unwrap();
    sqlx::query!("SELECT id FROM email_links WHERE id = $1 FOR SHARE", link)
        .fetch_one(&mut *population)
        .await
        .unwrap();
    let blocked = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        service.initialize(again.clone()),
    )
    .await
    .expect("the reconnect waited past its lock timeout");
    assert!(
        matches!(blocked, Err(InitializationError::Contended)),
        "{blocked:?}"
    );
    // The attempt survives, so the same connection can be retried.
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM in_progress_user_link WHERE id = $1",
            again.attempt
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(1)
    );
    population.rollback().await.unwrap();

    assert_eq!(service.initialize(again).await.unwrap(), link);
}

async fn imap_link(db: &PgPool, owner: &MacroUserIdStr<'_>, email: &str) -> Uuid {
    let id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider) VALUES ($1,$2,'fusion',$3,'IMAP')",
        id,
        owner.as_ref(),
        email
    )
    .execute(db)
    .await
    .unwrap();
    id
}

async fn gmail_admission(
    db: &PgPool,
    actor: &MacroUserIdStr<'_>,
    email: &str,
) -> Result<(), InitializationError> {
    let mut tx = db.begin().await.unwrap();
    lock_gmail_connection(&mut tx, actor.as_ref(), email).await
}

async fn outlook_admission(
    db: &PgPool,
    request: &InitializeMailbox,
    email: &str,
) -> Result<(), InitializationError> {
    let mut tx = db.begin().await.unwrap();
    let grant = VerifiedMailboxGrant {
        email: email.into(),
        ..grant(request.actor_fusion_id)
    };
    snapshot(&mut tx, request, &grant).await.map(|_| ())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_users_imap_link_neither_blocks_nor_reveals_gmail_or_outlook(db: PgPool) {
    let connecting = actor(&db, "actor@example.com").await;
    let squatter = actor(&db, "squatter@example.com").await;
    let request = attempt(&db, connecting.clone()).await;
    imap_link(&db, &squatter.1, "Claimed@Example.com").await;

    gmail_admission(&db, &connecting.1, "claimed@example.com")
        .await
        .unwrap();
    outlook_admission(&db, &request, "claimed@example.com")
        .await
        .unwrap();
    // The claim stays its owner's: it still blocks the squatter's own connect.
    assert!(matches!(
        gmail_admission(&db, &squatter.1, "claimed@example.com").await,
        Err(InitializationError::IdentityConflict)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn gmail_and_outlook_still_refuse_every_other_cross_provider_address(db: PgPool) {
    let connecting = actor(&db, "actor@example.com").await;
    let delegator = actor(&db, "delegator@example.com").await;
    let own = actor(&db, "own@example.com").await;
    let request = attempt(&db, connecting.clone()).await;

    // The actor's own IMAP link.
    imap_link(&db, &connecting.1, "mine@example.com").await;
    // Another user's IMAP link the actor can read through an edge.
    let shared = imap_link(&db, &delegator.1, "shared@example.com").await;
    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1,$2,$3)",
        connecting.1.as_ref(),
        delegator.1.as_ref(),
        shared
    )
    .execute(&db)
    .await
    .unwrap();
    // The address's own account holds an IMAP link at it, where Gmail and
    // Outlook would put the new link.
    imap_link(&db, &own.1, "own@example.com").await;
    // Another user's Outlook and Gmail links.
    sqlx::query!(
        "INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider) VALUES ($1,$2,'fusion','outlook@example.com','OUTLOOK'), ($3,$2,'fusion','gmail@example.com','GMAIL')",
        macro_uuid::generate_uuid_v7(),
        delegator.1.as_ref(),
        macro_uuid::generate_uuid_v7(),
    )
    .execute(&db)
    .await
    .unwrap();

    for email in [
        "MINE@example.com",
        "shared@example.com",
        "own@example.com",
        "outlook@example.com",
    ] {
        assert!(
            matches!(
                gmail_admission(&db, &connecting.1, email).await,
                Err(InitializationError::IdentityConflict)
            ),
            "gmail {email}"
        );
    }
    for email in [
        "MINE@example.com",
        "shared@example.com",
        "own@example.com",
        "gmail@example.com",
    ] {
        assert!(
            matches!(
                outlook_admission(&db, &request, email).await,
                Err(InitializationError::IdentityConflict)
            ),
            "outlook {email}"
        );
    }
}
