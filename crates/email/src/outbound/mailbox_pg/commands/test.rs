use super::*;
use crate::domain::mailbox::claim::StreamClaim;
use crate::domain::mailbox::schedule::POLL_INTERVALS;
use crate::domain::{models::mailbox_action::MailboxAction, ports::EmailRepo};
use crate::outbound::mailbox_pg::test::{fixture, page, snapshot};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;

mod action_groups;
mod fifo;
mod target_budget;
mod target_facts;

async fn setup(
    db: &PgPool,
) -> (
    PgMailboxSync,
    crate::outbound::EmailPgRepo,
    MessageLease,
    Uuid,
) {
    setup_for_provider(db, crate::domain::models::UserProvider::Outlook).await
}

async fn setup_for_provider(
    db: &PgPool,
    provider: crate::domain::models::UserProvider,
) -> (
    PgMailboxSync,
    crate::outbound::EmailPgRepo,
    MessageLease,
    Uuid,
) {
    let (sync, link) = super::super::test::fixture_for_provider(db, provider).await;
    let stream = sync
        .claim_stream(macro_uuid::generate_uuid_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    sync.commit_page(&stream, &page(), POLL_INTERVALS)
        .await
        .unwrap();
    let work = sync
        .claim_message(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    sync.ingest(
        &work,
        snapshot(link, work.provider_id.as_str(), Default::default(), "v1"),
    )
    .await
    .unwrap();
    let thread = sqlx::query_scalar!(
        "SELECT thread_id FROM email_messages WHERE link_id = $1 AND provider_id = $2",
        link,
        work.provider_id.as_str()
    )
    .fetch_one(db)
    .await
    .unwrap();
    (
        sync,
        crate::outbound::EmailPgRepo::new(db.clone()),
        work,
        thread,
    )
}
fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("outlook-test@example.com").unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_old_binary_command_lease_is_not_claimed_again_after_its_commit(db: PgPool) {
    let (sync, repo, work, thread) = setup(&db).await;
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let id = repo
        .enqueue_mailbox_action(
            work.mailbox.link_id,
            owner(),
            &MailboxAction::Read(true),
            &MailboxAction::Read(true).targets(&messages),
        )
        .await
        .unwrap();
    let mut old = db.begin().await.unwrap();
    sqlx::query!("SELECT 1 AS locked FROM pg_advisory_xact_lock(hashtextextended('email.outlook.mutation-claims',0))")
        .fetch_one(&mut *old).await.unwrap();
    // Main's lease write holds the command row as well as its legacy key.
    sqlx::query!("UPDATE email_mailbox_commands SET status='running',lease_id=$2,lease_until=now()+interval '3 minutes' WHERE id=$1",id,Uuid::now_v7())
        .execute(&mut *old).await.unwrap();
    // The held-key probe tests establish exclusion. Once the old lease
    // commits, a new claimer must respect it rather than lease it again.
    old.commit().await.unwrap();
    assert!(
        sync.claim_command(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn newer_intent_survives_sync_and_ack_of_an_older_command(db: PgPool) {
    let (sync, repo, work, thread) = setup(&db).await;
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let id = messages[0].id;
    let first = repo
        .enqueue_mailbox_action(
            work.mailbox.link_id,
            owner(),
            &MailboxAction::Read(true),
            &MailboxAction::Read(true).targets(&messages),
        )
        .await
        .unwrap();
    let lease = sync
        .claim_command(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert_eq!(lease.id, first);
    let context = sync.command_context(&lease).await.unwrap();
    let target = context.target.unwrap();
    sync.ingest(
        &work,
        snapshot(
            work.mailbox.link_id,
            work.provider_id.as_str(),
            Default::default(),
            "v2",
        ),
    )
    .await
    .unwrap();
    let row = sqlx::query!(
        "SELECT is_read,mailbox_state FROM email_messages WHERE id = $1",
        id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(row.is_read);
    assert_eq!(
        row.mailbox_state.unwrap()["is_read"],
        false,
        "observed provider state stays separate"
    );
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let second = repo
        .enqueue_mailbox_action(
            work.mailbox.link_id,
            owner(),
            &MailboxAction::Read(false),
            &MailboxAction::Read(false).targets(&messages),
        )
        .await
        .unwrap();
    let mut confirmed = snapshot(
        work.mailbox.link_id,
        work.provider_id.as_str(),
        Default::default(),
        "v3",
    );
    confirmed.state.is_read = true;
    sync.confirm_target(&lease, &target, Some(&confirmed.into()))
        .await
        .unwrap();
    let row = sqlx::query!("SELECT m.is_read,p.command_id FROM email_messages m JOIN email_pending_mailbox_state p ON p.message_id = m.id WHERE m.id = $1",id).fetch_one(&db).await.unwrap();
    assert!(!row.is_read);
    assert_eq!(row.command_id, second);
    sync.finish_command(&lease, CommandCompletion::Succeeded)
        .await
        .unwrap();
    assert_eq!(
        sync.claim_command(macro_uuid::generate_uuid_v7())
            .await
            .unwrap()
            .into_lease()
            .unwrap()
            .id,
        second
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn acceptance_rechecks_access_and_expired_worker_cannot_confirm(db: PgPool) {
    let (sync, repo, work, thread) = setup(&db).await;
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let targets = MailboxAction::Flagged(true).targets(&messages);
    assert!(
        repo.enqueue_mailbox_action(
            work.mailbox.link_id,
            MacroUserIdStr::try_from_email("stranger@example.com").unwrap(),
            &MailboxAction::Flagged(true),
            &targets
        )
        .await
        .is_err()
    );
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM email_mailbox_commands")
            .fetch_one(&db)
            .await
            .unwrap(),
        Some(0)
    );
    repo.enqueue_mailbox_action(
        work.mailbox.link_id,
        owner(),
        &MailboxAction::Flagged(true),
        &targets,
    )
    .await
    .unwrap();
    let old = sync
        .claim_command(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    let target = sync.command_context(&old).await.unwrap().target.unwrap();
    sqlx::query!(
        "UPDATE email_mailbox_commands SET lease_until = now() - interval '1 second' WHERE id = $1",
        old.id
    )
    .execute(&db)
    .await
    .unwrap();
    let new = sync
        .claim_command(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert_ne!(old.lease_id, new.lease_id);
    assert!(matches!(
        sync.confirm_target(&old, &target, None).await,
        Err(MailboxError::Stale)
    ));
    assert!(matches!(
        sync.renew_command(&old).await,
        Err(MailboxError::Stale)
    ));
    sync.fail_target(&new, &target, false).await.unwrap();
    assert!(
        !sqlx::query_scalar!(
            "SELECT is_starred FROM email_messages WHERE id = $1",
            target.message_id
        )
        .fetch_one(&db)
        .await
        .unwrap()
    );
}

#[derive(Clone)]
struct UncertainProvider {
    state: std::sync::Arc<std::sync::Mutex<email_api_client::domain::models::MailboxOrganization>>,
    writes: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}
impl MailboxGateway for UncertainProvider {
    async fn folders(
        &self,
        _: MailboxKey,
    ) -> Result<
        email_api_client::domain::models::MailFolderCatalog,
        email_api_client::domain::models::EmailApiError,
    > {
        unreachable!()
    }
    async fn changes(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: Option<&StreamToken>,
        _: email_api_client::domain::models::RoundStart,
    ) -> Result<MailboxChangePage, email_api_client::domain::models::EmailApiError> {
        unreachable!()
    }
    async fn message(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: &[MailFolder],
    ) -> Result<
        Option<email_api_client::domain::models::MailboxMessage>,
        email_api_client::domain::models::EmailApiError,
    > {
        unreachable!("commands must not fetch bodies or attachments")
    }
    async fn admitted_requests(&self, _: MailboxKey) -> Option<u64> {
        None
    }
}
impl MailboxCommandGateway for UncertainProvider {
    async fn organization(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        _: &[MailFolder],
    ) -> Result<
        Option<email_api_client::domain::models::MailboxOrganization>,
        email_api_client::domain::models::EmailApiError,
    > {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Some(self.state.lock().unwrap().clone()))
    }
    async fn apply(
        &self,
        _: MailboxKey,
        _: &ProviderId,
        action: &email_api_client::domain::models::MessageAction,
        _: Option<&str>,
    ) -> Result<
        email_api_client::domain::models::MessageWriteReceipt,
        email_api_client::domain::models::EmailApiError,
    > {
        self.writes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let email_api_client::domain::models::MessageAction::SetRead(value) = action else {
            panic!("unexpected action")
        };
        self.state.lock().unwrap().state.is_read = *value;
        Err(email_api_client::domain::models::EmailApiError::Transient {
            message: "response lost after the provider applied the write".into(),
        })
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unknown_write_is_confirmed_before_retry_and_revoked_access_stops_execution(db: PgPool) {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    let (sync, repo, work, thread) = setup(&db).await;
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let command = repo
        .enqueue_mailbox_action(
            work.mailbox.link_id,
            owner(),
            &MailboxAction::Read(true),
            &MailboxAction::Read(true).targets(&messages),
        )
        .await
        .unwrap();
    let provider = UncertainProvider {
        state: Arc::new(Mutex::new(
            snapshot(
                work.mailbox.link_id,
                work.provider_id.as_str(),
                Default::default(),
                "one",
            )
            .into(),
        )),
        writes: Arc::new(AtomicUsize::new(0)),
        reads: Arc::new(AtomicUsize::new(0)),
    };
    let service = MailboxCommandService::new(sync.clone(), provider.clone());
    assert!(service.execute_once().await.is_err());
    sqlx::query!(
        "UPDATE email_mailbox_commands SET available_at = now() WHERE id = $1",
        command
    )
    .execute(&db)
    .await
    .unwrap();
    service.execute_once().await.unwrap();
    service.execute_once().await.unwrap();
    assert_eq!(
        provider.writes.load(Ordering::SeqCst),
        1,
        "a committed write with a lost response must not be sent again"
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT status FROM email_mailbox_commands WHERE id = $1",
            command
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        "succeeded"
    );
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let next = repo
        .enqueue_mailbox_action(
            work.mailbox.link_id,
            owner(),
            &MailboxAction::Read(false),
            &MailboxAction::Read(false).targets(&messages),
        )
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE email_links SET macro_id = 'macro|new-owner@example.com' WHERE id = $1",
        work.mailbox.link_id
    )
    .execute(&db)
    .await
    .unwrap();
    let reads = provider.reads.load(Ordering::SeqCst);
    service.execute_once().await.unwrap();
    assert_eq!(
        provider.reads.load(Ordering::SeqCst),
        reads,
        "revoked actors cannot acquire provider access"
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT status FROM email_mailbox_commands WHERE id = $1",
            next
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        "cancelled"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn category_projection_keeps_latest_intent_across_sync_failure_and_deletion(db: PgPool) {
    use crate::domain::mailbox::settings::MailboxSettingsRepository;
    let (sync, repo, work, thread) = setup(&db).await;
    let link = work.mailbox.link_id;
    let label = Uuid::now_v7();
    sqlx::query!("INSERT INTO email_labels(id,link_id,provider_label_id,name,type) VALUES($1,$2,'Projects','Projects','User')",label,link).execute(&db).await.unwrap();
    let messages = repo.mailbox_action_messages(link, thread).await.unwrap();
    let message = messages[0].id;
    let add = MailboxAction::Category {
        name: "Projects".into(),
        present: true,
    };
    repo.enqueue_mailbox_action(link, owner(), &add, &add.targets(&messages))
        .await
        .unwrap();
    assert!(
        repo.labels_by_message_ids(&[message], Some(&owner()))
            .await
            .unwrap()[&message]
            .iter()
            .any(|label| label.provider_label_id == "Projects")
    );
    // A stale provider observation must not undo the user's accepted category.
    sync.ingest(
        &work,
        snapshot(link, work.provider_id.as_str(), Default::default(), "v2"),
    )
    .await
    .unwrap();
    assert!(
        repo.labels_by_message_ids(&[message], Some(&owner()))
            .await
            .unwrap()[&message]
            .iter()
            .any(|label| label.provider_label_id == "Projects")
    );
    let first = sync
        .claim_command(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    let target = sync.command_context(&first).await.unwrap().target.unwrap();
    let remove = MailboxAction::Category {
        name: "Projects".into(),
        present: false,
    };
    repo.enqueue_mailbox_action(link, owner(), &remove, &remove.targets(&messages))
        .await
        .unwrap();
    let mut remote = snapshot(link, work.provider_id.as_str(), Default::default(), "v3");
    remote.tags = vec!["Projects".into()];
    sync.confirm_target(&first, &target, Some(&remote.into()))
        .await
        .unwrap();
    sync.finish_command(&first, CommandCompletion::Succeeded)
        .await
        .unwrap();
    assert!(
        !repo
            .labels_by_message_ids(&[message], Some(&owner()))
            .await
            .unwrap()
            .get(&message)
            .is_some_and(|labels| labels
                .iter()
                .any(|label| label.provider_label_id == "Projects"))
    );
    let second = sync
        .claim_command(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    let target = sync.command_context(&second).await.unwrap().target.unwrap();
    // Failure removes only its overlay, revealing the confirmed provider fact.
    sync.fail_target(&second, &target, false).await.unwrap();
    sync.finish_command(&second, CommandCompletion::Failed)
        .await
        .unwrap();
    let operations = repo.thread_mailbox_operations(link, thread).await.unwrap();
    assert_eq!(operations.len(), 1);
    assert!(matches!(
        operations[0].state,
        crate::domain::models::mailbox_action::MailboxOperationState::Failed
    ));
    assert!(
        repo.thread_mailbox_operations(Uuid::now_v7(), thread)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.labels_by_message_ids(&[message], Some(&owner()))
            .await
            .unwrap()[&message]
            .iter()
            .any(|label| label.provider_label_id == "Projects")
    );
    // Deletion waits for previously accepted category work, and rejects new assignment.
    repo.enqueue_mailbox_action(link, owner(), &add, &add.targets(&messages))
        .await
        .unwrap();
    sync.delete_label(&owner(), link, label).await.unwrap();
    assert!(
        !repo
            .labels_by_message_ids(&[message], Some(&owner()))
            .await
            .unwrap()
            .get(&message)
            .is_some_and(|labels| labels
                .iter()
                .any(|label| label.provider_label_id == "Projects"))
    );
    assert!(
        repo.enqueue_mailbox_action(link, owner(), &add, &add.targets(&messages))
            .await
            .is_err()
    );
    assert!(
        sync.claim_settings(Uuid::now_v7(), false, true)
            .await
            .unwrap()
            .is_none()
    );
    let last = sync
        .claim_command(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    let target = sync.command_context(&last).await.unwrap().target.unwrap();
    sync.confirm_target(&last, &target, None).await.unwrap();
    sync.finish_command(&last, CommandCompletion::Succeeded)
        .await
        .unwrap();
    assert_eq!(
        sync.claim_settings(Uuid::now_v7(), false, true)
            .await
            .unwrap()
            .unwrap()
            .kind,
        crate::domain::mailbox::settings::SettingsWorkKind::DeleteLabel
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn acceptance_order_wins_over_transaction_start_order(db: PgPool) {
    let (sync, repo, work, thread) = setup(&db).await;
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let first = repo
        .enqueue_mailbox_action(
            work.mailbox.link_id,
            owner(),
            &MailboxAction::Read(true),
            &MailboxAction::Read(true).targets(&messages),
        )
        .await
        .unwrap();
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let second = repo
        .enqueue_mailbox_action(
            work.mailbox.link_id,
            owner(),
            &MailboxAction::Read(false),
            &MailboxAction::Read(false).targets(&messages),
        )
        .await
        .unwrap();
    // Reproduce a transaction that started first but waited for the mailbox
    // acceptance lock and committed its newer intent last.
    sqlx::query!(
        "UPDATE email_mailbox_commands SET created_at=now()-interval '1 day' WHERE id=$1",
        second
    )
    .execute(&db)
    .await
    .unwrap();
    let lease = sync
        .claim_command(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert_eq!(lease.id, first);
    assert!(
        sync.claim_command(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
    let target = sync.command_context(&lease).await.unwrap().target.unwrap();
    sync.confirm_target(&lease, &target, None).await.unwrap();
    sync.finish_command(&lease, CommandCompletion::Succeeded)
        .await
        .unwrap();
    assert_eq!(
        sync.claim_command(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .unwrap()
            .id,
        second
    );
    let operations = repo
        .thread_mailbox_operations(work.mailbox.link_id, thread)
        .await
        .unwrap();
    assert_eq!(operations[0].id, second);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reopening_a_read_thread_queues_no_command(db: PgPool) {
    let (_, repo, work, thread) = setup(&db).await;
    let link = work.mailbox.link_id;
    let messages = repo.mailbox_action_messages(link, thread).await.unwrap();
    repo.enqueue_mailbox_action(
        link,
        owner(),
        &MailboxAction::Read(true),
        &MailboxAction::Read(true).targets(&messages),
    )
    .await
    .unwrap();
    let messages = repo.mailbox_action_messages(link, thread).await.unwrap();
    assert!(messages[0].is_read, "the accepted intent is the read state");
    assert!(MailboxAction::Read(true).targets(&messages).is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unresumable_commands_are_not_reported_as_pending(db: PgPool) {
    let (sync, repo, work, thread) = setup(&db).await;
    let link = work.mailbox.link_id;
    let messages = repo.mailbox_action_messages(link, thread).await.unwrap();
    repo.enqueue_mailbox_action(
        link,
        owner(),
        &MailboxAction::Read(true),
        &MailboxAction::Read(true).targets(&messages),
    )
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE email_mailbox_commands SET status='unknown' WHERE link_id=$1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let operations = repo.thread_mailbox_operations(link, thread).await.unwrap();
    assert!(matches!(
        operations[0].state,
        crate::domain::models::mailbox_action::MailboxOperationState::Cancelled
    ));
    sqlx::query!(
        "UPDATE email_links SET sync_generation=sync_generation+1 WHERE id=$1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(
        sync.claim_command(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
    assert!(
        repo.thread_mailbox_operations(link, thread)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_command_this_binary_cannot_decode_is_deferred_unchanged_until_one_can(db: PgPool) {
    let (sync, repo, work, thread) = setup(&db).await;
    let link = work.mailbox.link_id;
    let messages = repo.mailbox_action_messages(link, thread).await.unwrap();
    let action = MailboxAction::Read(true);
    let unreadable = repo
        .enqueue_mailbox_action(link, owner(), &action, &action.targets(&messages))
        .await
        .unwrap();
    sqlx::query!(
        r#"UPDATE email_mailbox_commands
        SET intent='{"kind":"read","value":"invalid"}', available_at=now()-interval '1 minute'
        WHERE id=$1"#,
        unreadable
    )
    .execute(&db)
    .await
    .unwrap();

    assert!(matches!(
        sync.claim_command(Uuid::now_v7()).await.unwrap(),
        SyncClaim::Progress
    ));
    let state = sqlx::query!(
        r#"SELECT status, lease_id, attempts, intent,
            blocked_until > now() + interval '4 minutes' AS "held!"
        FROM email_mailbox_commands WHERE id=$1"#,
        unreadable
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(state.status, "pending");
    assert!(state.lease_id.is_none());
    assert_eq!(state.attempts, 0);
    assert_eq!(state.intent["value"], "invalid");
    assert!(state.held);
    let overlays = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_pending_mailbox_state WHERE command_id=$1"#,
        unreadable,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(
        overlays > 0,
        "its pending overlay stays for the binary that runs it"
    );
    let deferral = sqlx::query!(
        "SELECT deferrals FROM email_mailbox_work_decode_deferrals WHERE work='commands' AND work_id=$1",
        unreadable
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(deferral.deferrals, 1);
    assert!(
        sync.claim_command(Uuid::now_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );

    // A binary that can read it takes it up once its retry time comes.
    sqlx::query!(
        r#"UPDATE email_mailbox_commands SET intent='{"kind":"read","value":true}', blocked_until=now() WHERE id=$1"#,
        unreadable
    )
    .execute(&db)
    .await
    .unwrap();
    let lease = sync
        .claim_command(Uuid::now_v7())
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    assert_eq!(lease.id, unreadable);
    assert_eq!(
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM email_mailbox_work_decode_deferrals WHERE work_id=$1"#,
            unreadable
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        0
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_quarantined_command_overlay_is_cleaned_once_its_lock_frees(db: PgPool) {
    let (sync, repo, work, thread) = setup(&db).await;
    let link = work.mailbox.link_id;
    let messages = repo.mailbox_action_messages(link, thread).await.unwrap();
    let action = MailboxAction::Read(true);
    let quarantined = repo
        .enqueue_mailbox_action(link, owner(), &action, &action.targets(&messages))
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE email_mailbox_commands SET status='failed' WHERE id=$1",
        quarantined
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_mailbox_work_quarantine (work,work_id,link_id,reason,cleanup_at) VALUES ('commands',$1,$2,'probe_budget',now())",
        quarantined,
        link
    )
    .execute(&db)
    .await
    .unwrap();

    let mut overlay_lock = db.begin().await.unwrap();
    sqlx::query!(
        "SELECT message_id FROM email_pending_mailbox_state WHERE command_id=$1 FOR UPDATE",
        quarantined
    )
    .fetch_one(&mut *overlay_lock)
    .await
    .unwrap();
    sync.cleanup_command_quarantine().await.unwrap();
    let quarantine = sqlx::query!(
        "SELECT reason,cleanup_at>now() AS deferred FROM email_mailbox_work_quarantine WHERE work='commands' AND work_id=$1",
        quarantined
    ).fetch_one(&db).await.unwrap();
    assert_eq!(quarantine.reason, "probe_budget");
    assert_eq!(quarantine.deferred, Some(true));
    overlay_lock.rollback().await.unwrap();
    sqlx::query!(
        "UPDATE email_mailbox_work_quarantine SET cleanup_at=now() WHERE work='commands' AND work_id=$1",
        quarantined
    ).execute(&db).await.unwrap();
    let (first, second) = tokio::join!(
        sync.cleanup_command_quarantine(),
        sync.cleanup_command_quarantine(),
    );
    first.unwrap();
    second.unwrap();
    let overlays = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM email_pending_mailbox_state WHERE command_id=$1"#,
        quarantined,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(overlays, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_behind_a_stuck_claim_lock_fails_fast(db: PgPool) {
    let (sync, _) = fixture(&db).await;

    let mut claim = db.begin().await.unwrap();
    sqlx::query!("SELECT 1 AS locked FROM pg_advisory_xact_lock(hashtextextended('email.mailbox.mutation-claims:OUTLOOK',0))")
        .fetch_one(&mut *claim)
        .await
        .unwrap();

    let blocked = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        sync.claim_command(macro_uuid::generate_uuid_v7()),
    )
    .await
    .expect("a command claim must return before the five-second link writer timeout");
    assert!(
        matches!(
            &blocked,
            Err(MailboxError::Database(DatabaseFailure::DeadlineExceeded))
        ),
        "{:?}",
        blocked.as_ref().err()
    );

    claim.rollback().await.unwrap();
    assert!(
        sync.claim_command(macro_uuid::generate_uuid_v7())
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_mailbox_action_gives_up_behind_a_population(db: PgPool) {
    let (_, repo, work, thread) = setup(&db).await;
    let messages = repo
        .mailbox_action_messages(work.mailbox.link_id, thread)
        .await
        .unwrap();
    let targets = MailboxAction::Flagged(true).targets(&messages);
    let enqueue = || {
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            repo.enqueue_mailbox_action(
                work.mailbox.link_id,
                owner(),
                &MailboxAction::Flagged(true),
                &targets,
            ),
        )
    };
    let commands = || async {
        sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM email_mailbox_commands"#)
            .fetch_one(&db)
            .await
            .unwrap()
    };

    // Commands take their acceptance order under the exclusive link lock, so
    // a mailbox action still waits for a CRM population, then gives up.
    let mut population = db.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM email_links WHERE id = $1 FOR SHARE",
        work.mailbox.link_id
    )
    .fetch_one(&mut *population)
    .await
    .unwrap();
    let blocked = enqueue().await.expect("waited past its lock timeout");
    assert!(matches!(
        blocked,
        Err(crate::domain::models::EmailErr::Contended)
    ));
    assert_eq!(commands().await, 0);
    population.rollback().await.unwrap();

    enqueue()
        .await
        .expect("waited past its lock timeout")
        .unwrap();
    assert_eq!(commands().await, 1);
}
