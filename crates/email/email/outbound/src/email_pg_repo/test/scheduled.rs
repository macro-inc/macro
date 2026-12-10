use super::*;
use email_core::scheduled::{EmailSchedulingRepo, EmailSchedulingService, ScheduleChange};
use email_core::service::EmailServiceImpl;
use email_db_client::messages::scheduled::get::get_and_start_processing_scheduled_message;
use macro_event_broker_core::NoopMacroEventBroker;

fn identity() -> (Uuid, Uuid) {
    (
        Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap(),
        Uuid::parse_str("ee000002-0000-0000-0000-000000000002").unwrap(),
    )
}

fn actor() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user1@test.com").unwrap()
}

fn future() -> ScheduleChange {
    ScheduleChange::Set(Utc::now() + chrono::Duration::hours(1))
}

async fn wait_for_transaction_waiter(pool: &Pool<Postgres>, blocker: i32) -> anyhow::Result<()> {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let waiting = sqlx::query_scalar!(
                "SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND $1 = ANY(pg_blocking_pids(pid))) AS \"exists!\"",
                blocker,
            ).fetch_one(pool).await?;
            if waiting {
                return Ok::<_, sqlx::Error>(());
            }
            tokio::task::yield_now().await;
        }
    }).await??;
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn schedule_update_cancel_is_atomic_and_idempotent(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    assert!(
        repo.change_schedule(link, message, &actor(), future(), None, 0)
            .await?
            .is_some()
    );
    let later = Utc::now() + chrono::Duration::hours(2);
    repo.change_schedule(link, message, &actor(), ScheduleChange::Set(later), None, 0)
        .await?;
    let schedule = sqlx::query!(
        "SELECT send_time, sent, processing FROM email_scheduled_messages WHERE message_id = $1",
        message
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        schedule.send_time.timestamp_micros(),
        later.timestamp_micros()
    );
    assert!(!schedule.sent && !schedule.processing);
    assert!(
        repo.change_schedule(link, message, &actor(), ScheduleChange::Cancel, None, 0)
            .await?
            .is_some()
    );
    assert!(
        repo.change_schedule(link, message, &actor(), ScheduleChange::Cancel, None, 0)
            .await?
            .is_none()
    );
    let wrong_link = Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc")?;
    assert!(matches!(
        repo.change_schedule(
            wrong_link,
            message,
            &actor(),
            ScheduleChange::Cancel,
            None,
            0
        )
        .await,
        Err(EmailErr::MessageNotFound(_))
    ));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn sent_or_claimed_delivery_rejects_update_cancel_and_migration(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    sqlx::query!(
        "UPDATE email_scheduled_messages SET processing = true WHERE message_id = $1",
        message
    )
    .execute(&pool)
    .await?;
    for change in [future(), ScheduleChange::Cancel] {
        assert!(matches!(
            repo.change_schedule(link, message, &actor(), change, None, 0)
                .await,
            Err(EmailErr::MessageDeliveryConflict(_))
        ));
    }
    assert!(
        repo.delete_draft_message(
            message,
            Uuid::parse_str("11111111-1111-1111-1111-111111111111")?,
            &[link],
            None,
            0
        )
        .await?
        .is_none()
    );
    sqlx::query!(
        "UPDATE email_scheduled_messages SET processing = false, sent = true WHERE message_id = $1",
        message
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        repo.change_schedule(link, message, &actor(), future(), None, 0)
            .await,
        Err(EmailErr::MessageDeliveryConflict(_))
    ));
    let sent_message = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    assert!(matches!(
        repo.change_schedule(link, sent_message, &actor(), future(), None, 0)
            .await,
        Err(EmailErr::MessageDeliveryConflict(_))
    ));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn service_authorizes_actor_and_validates_future_time(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let service = EmailServiceImpl::from(email_core::service::EmailServiceParts {
        sender_provider: std::sync::Arc::new(email_core::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: std::sync::Arc::new(
            email_core::shared_thread_replies::NoSharedThreadReplies,
        ),
        email_repo: EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
        ),
        frecency_service: (),
        enqueuer: (),
        crm_service: (),
        entity_access_management_service: (),
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 5,
    });
    let (link, message) = identity();
    let stranger = MacroUserIdStr::parse_from_str("macro|stranger@example.com")?;
    assert!(matches!(
        service
            .change_schedule(stranger, link, message, future(), None, 0)
            .await,
        Err(EmailErr::Unauthorized)
    ));
    assert!(matches!(
        service
            .change_schedule(
                actor(),
                link,
                message,
                ScheduleChange::Set(Utc::now()),
                None,
                0
            )
            .await,
        Err(EmailErr::InvalidScheduleTime)
    ));
    service
        .change_schedule(actor(), link, message, future(), None, 0)
        .await?;
    service
        .change_schedule(actor(), link, message, ScheduleChange::Cancel, None, 0)
        .await?;
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn scheduled_source_rejects_delete_and_migration_into_existing_reply(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use crm_core::service::NoOpCrmService;
    use email_core::models::CreateDraftInput;
    use email_core::ports::NoOpEnqueuer;
    use {
        frecency_core::services::FrecencyQueryServiceImpl,
        frecency_outbound::postgres::FrecencyPgStorage,
    };

    let service = EmailServiceImpl::from(email_core::service::EmailServiceParts {
        sender_provider: std::sync::Arc::new(email_core::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: std::sync::Arc::new(
            email_core::shared_thread_replies::NoSharedThreadReplies,
        ),
        email_repo: EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        ),
        frecency_service: FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(pool.clone())),
        enqueuer: NoOpEnqueuer,
        crm_service: NoOpCrmService,
        entity_access_management_service: (),
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 5,
    });
    let (link, message) = identity();
    service
        .change_schedule(actor(), link, message, future(), None, 0)
        .await?;
    assert!(matches!(
        service.delete_draft_for_user_impl(actor(), message, 0).await,
        Err(EmailErr::MessageDeliveryConflict(id)) if id == message
    ));
    let target_link = Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc")?;
    let target_draft = Uuid::parse_str("ee000005-0000-0000-0000-000000000005")?;
    let input = CreateDraftInput {
        frozen_signature_html: None,
        draft_generation: 0,
        sender_email: None,
        db_id: Some(message),
        provider_id: None,
        replying_to_id: Some(Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?),
        provider_thread_id: None,
        thread_db_id: None,
        subject: "must not overwrite the target reply".to_string(),
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("stale autosave".to_string()),
        body_html: None,
        body_macro: None,
        body_markdown: None,
        headers_json: None,
        send_time: None,
        include_signature: None,
        actor: None,
        draft_client_binding: None,
        thread_client_binding: None,
    };
    assert!(matches!(
        service
            .save_draft_for_user_impl(actor(), Some(target_link), input)
            .await,
        Err(EmailErr::MessageDeliveryConflict(id)) if id == message
    ));
    let subject = sqlx::query_scalar!(
        "SELECT subject FROM email_messages WHERE id = $1",
        target_draft
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(subject.as_deref(), Some("Re: Hello World"));
    assert!(
        service
            .email_repo()
            .get_simple_message(message, &[link])
            .await?
            .is_some()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn waiting_transition_observes_committed_claim(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    let mut tx = pool.begin().await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query!(
        "SELECT id FROM email_messages WHERE id = $1 FOR UPDATE",
        message
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE email_scheduled_messages SET processing = true WHERE message_id = $1",
        message
    )
    .execute(&mut *tx)
    .await?;
    let cancel = tokio::spawn(async move {
        repo.change_schedule(link, message, &actor(), ScheduleChange::Cancel, None, 0)
            .await
    });
    wait_for_transaction_waiter(&pool, blocker).await?;
    tx.commit().await?;
    assert!(matches!(
        cancel.await?,
        Err(EmailErr::MessageDeliveryConflict(_))
    ));
    Ok(())
}

fn stale_input(message: Uuid) -> ResolvedDraftInput {
    ResolvedDraftInput {
        draft_generation: 0,
        db_id: message,
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id: Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap(),
        subject: "stale autosave".into(),
        from_name: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: None,
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: None,
        actor_id: None,
        draft_client_id: None,
        thread_client_id: None,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn stale_autosave_cannot_mutate_confirmed_claimed_or_sent_message(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    let input = stale_input(message);
    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    assert!(matches!(
        repo.insert_message(&input, &contacts, link, None, true)
            .await,
        Err(EmailErr::MessageDeliveryConflict(_))
    ));
    sqlx::query!("UPDATE email_scheduled_messages SET send_time = NOW() - INTERVAL '1 minute' WHERE message_id = $1", message)
        .execute(&pool).await?;
    assert!(
        get_and_start_processing_scheduled_message(&pool, link, message)
            .await?
            .is_some()
    );
    assert!(matches!(
        repo.insert_message(&input, &contacts, link, None, true)
            .await,
        Err(EmailErr::MessageDeliveryConflict(_))
    ));
    let mut tx = pool.begin().await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query!(
        "UPDATE email_messages SET is_sent = true, is_draft = false WHERE id = $1",
        message
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE email_scheduled_messages SET sent = true, processing = false WHERE message_id = $1",
        message
    )
    .execute(&mut *tx)
    .await?;
    let save = tokio::spawn(async move {
        repo.insert_message(&input, &contacts, link, None, true)
            .await
    });
    wait_for_transaction_waiter(&pool, blocker).await?;
    tx.commit().await?;
    assert!(save.await??.is_none());
    let row = sqlx::query!(
        "SELECT is_sent, is_draft, subject FROM email_messages WHERE id = $1",
        message
    )
    .fetch_one(&pool)
    .await?;
    assert!(row.is_sent && !row.is_draft);
    assert_ne!(row.subject.as_deref(), Some("stale autosave"));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn first_save_waiting_on_insert_cannot_overwrite_newly_confirmed_message(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, _) = identity();
    let message = Uuid::new_v4();
    let input = stale_input(message);
    let mut tx = pool.begin().await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO email_messages (id, link_id, thread_id, subject, is_draft, is_sent) VALUES ($1, $2, $3, 'confirmed content', true, false)",
        message, link, input.thread_db_id,
    ).execute(&mut *tx).await?;
    sqlx::query!(
        "INSERT INTO email_scheduled_messages (message_id, link_id, send_time) VALUES ($1, $2, NOW() + INTERVAL '1 hour')",
        message, link,
    ).execute(&mut *tx).await?;
    let save = tokio::spawn(async move {
        repo.insert_message(
            &input,
            &UpsertedContacts {
                from_contact_id: None,
                recipients: vec![],
            },
            link,
            None,
            true,
        )
        .await
    });
    // Wait for the actual unique-key conflict, not just the task's first poll:
    // the initial SELECT must have missed the uncommitted message and the
    // upsert's statement snapshot must predate this transaction's commit.
    wait_for_transaction_waiter(&pool, blocker).await?;
    tx.commit().await?;
    assert!(matches!(
        save.await?,
        Err(EmailErr::MessageDeliveryConflict(_))
    ));
    let subject = sqlx::query_scalar!("SELECT subject FROM email_messages WHERE id = $1", message)
        .fetch_one(&pool)
        .await?;
    assert_eq!(subject.as_deref(), Some("confirmed content"));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn update_or_cancel_before_claim_prevents_stale_queue_delivery(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    sqlx::query!("UPDATE email_scheduled_messages SET send_time = NOW() - INTERVAL '1 minute' WHERE message_id = $1", message).execute(&pool).await?;
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    assert!(
        get_and_start_processing_scheduled_message(&pool, link, message)
            .await?
            .is_none()
    );
    repo.change_schedule(link, message, &actor(), ScheduleChange::Cancel, None, 0)
        .await?;
    assert!(
        get_and_start_processing_scheduled_message(&pool, link, message)
            .await?
            .is_none()
    );
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    sqlx::query!("UPDATE email_scheduled_messages SET send_time = NOW() - INTERVAL '1 minute' WHERE message_id = $1", message).execute(&pool).await?;
    assert!(
        get_and_start_processing_scheduled_message(&pool, link, message)
            .await?
            .is_some()
    );
    for change in [future(), ScheduleChange::Cancel] {
        assert!(matches!(
            repo.change_schedule(link, message, &actor(), change, None, 0)
                .await,
            Err(EmailErr::MessageDeliveryConflict(_))
        ));
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn initial_schedule_prepares_signature_but_time_updates_preserve_content(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let (link, message) = identity();
    sqlx::query!("INSERT INTO email_settings (link_id, signature_on_replies_forwards, signature) VALUES ($1, true, '<p>Regards</p>')", link)
        .execute(&pool).await?;
    sqlx::query!("UPDATE email_messages SET body_html_sanitized = '<p>Hello</p>', body_text = 'Hello' WHERE id = $1", message)
        .execute(&pool).await?;
    let service = EmailServiceImpl::from(email_core::service::EmailServiceParts {
        sender_provider: std::sync::Arc::new(email_core::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: std::sync::Arc::new(
            email_core::shared_thread_replies::NoSharedThreadReplies,
        ),
        email_repo: EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        ),
        frecency_service: (),
        enqueuer: (),
        crm_service: (),
        entity_access_management_service: (),
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 5,
    });
    service
        .change_schedule(actor(), link, message, future(), None, 0)
        .await?;
    let original = sqlx::query!(
        "SELECT body_html_sanitized, body_text FROM email_messages WHERE id = $1",
        message
    )
    .fetch_one(&pool)
    .await?;
    let html = original.body_html_sanitized.as_deref().unwrap();
    assert!(html.contains("Regards"));
    assert_eq!(html.matches("macro-email-signature").count(), 1);
    assert_eq!(original.body_text.as_deref(), Some("Hello\n\nRegards"));
    sqlx::query!(
        "UPDATE email_settings SET signature = '<p>Changed</p>' WHERE link_id = $1",
        link
    )
    .execute(&pool)
    .await?;
    service
        .change_schedule(actor(), link, message, future(), None, 0)
        .await?;
    let updated = sqlx::query!(
        "SELECT body_html_sanitized FROM email_messages WHERE id = $1",
        message
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(updated.body_html_sanitized, original.body_html_sanitized);
    service
        .change_schedule(actor(), link, message, ScheduleChange::Cancel, None, 0)
        .await?;
    service
        .change_schedule(actor(), link, message, future(), Some(false), 0)
        .await?;
    let excluded = sqlx::query!(
        "SELECT body_html_sanitized FROM email_messages WHERE id = $1",
        message
    )
    .fetch_one(&pool)
    .await?;
    assert!(
        !excluded
            .body_html_sanitized
            .unwrap()
            .contains("macro-email-signature")
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn scheduling_a_draft_from_an_alias_prepares_that_alias_signature(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let (link, message) = identity();
    sqlx::query!("INSERT INTO email_settings (link_id, signature_on_replies_forwards, signature) VALUES ($1, true, '<p>Inbox signature</p>')", link)
        .execute(&pool).await?;
    // The fixture draft is sent from alice@example.com; make it an alias.
    sqlx::query!("INSERT INTO email_alias_signatures (link_id, email_address, signature) VALUES ($1, 'alice@example.com', '<p>Alias signature</p>')", link)
        .execute(&pool).await?;
    sqlx::query!("UPDATE email_messages SET body_html_sanitized = '<p>Hello</p>', body_text = 'Hello' WHERE id = $1", message)
        .execute(&pool).await?;
    let service = EmailServiceImpl::from(email_core::service::EmailServiceParts {
        sender_provider: std::sync::Arc::new(email_core::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: std::sync::Arc::new(
            email_core::shared_thread_replies::NoSharedThreadReplies,
        ),
        email_repo: EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        ),
        frecency_service: (),
        enqueuer: (),
        crm_service: (),
        entity_access_management_service: (),
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 5,
    });
    service
        .change_schedule(actor(), link, message, future(), None, 0)
        .await?;
    let prepared = sqlx::query!(
        "SELECT body_html_sanitized, body_text FROM email_messages WHERE id = $1",
        message
    )
    .fetch_one(&pool)
    .await?;
    let html = prepared.body_html_sanitized.unwrap_or_default();
    assert!(html.contains("Alias signature"), "got: {html}");
    assert!(!html.contains("Inbox signature"), "got: {html}");
    assert_eq!(
        prepared.body_text.as_deref(),
        Some("Hello\n\nAlias signature")
    );
    Ok(())
}

struct ClaimRepo(Pool<Postgres>);

impl email_core::scheduled_delivery::ScheduledDeliveryRepo for ClaimRepo {
    async fn reconcile_deletion(&self, _: Uuid, _: Uuid) -> anyhow::Result<()> {
        Ok(())
    }
    type Claim = (Uuid, Uuid);
    type Sent = ();

    async fn try_claim(
        &self,
        link: Uuid,
        message: Uuid,
    ) -> anyhow::Result<Option<email_core::scheduled_delivery::ClaimedDelivery<Self::Claim>>> {
        Ok(
            get_and_start_processing_scheduled_message(&self.0, link, message)
                .await?
                .map(|_| email_core::scheduled_delivery::ClaimedDelivery {
                    claim: (link, message),
                    mode: email_core::scheduled_delivery::DeliveryMode::Send,
                }),
        )
    }
    async fn complete(&self, _: &Self::Claim, _: ()) -> anyhow::Result<()> {
        Ok(())
    }
    async fn begin_send(&self, _: &Self::Claim) -> anyhow::Result<bool> {
        Ok(true)
    }
    async fn record_acceptance(&self, _: &Self::Claim, _: &()) -> anyhow::Result<bool> {
        Ok(true)
    }
    async fn pause(
        &self,
        _: &Self::Claim,
        _: email_core::scheduled_delivery::DeliveryPause,
    ) -> anyhow::Result<()> {
        panic!("unexpected pause")
    }
    async fn release(&self, claim: &Self::Claim) -> anyhow::Result<()> {
        email_db_client::messages::scheduled::upsert::clear_scheduled_message_processing(
            &self.0, claim.0, claim.1,
        )
        .await?;
        Ok(())
    }
    async fn await_parent(&self, _: &Self::Claim) -> anyhow::Result<()> {
        panic!("unexpected wait for a parent")
    }
}

#[derive(Default)]
struct PendingProvider {
    entered: tokio::sync::Notify,
    finish: tokio::sync::Notify,
}

impl email_core::scheduled_delivery::ScheduledMessageSender<(Uuid, Uuid), ()> for PendingProvider {
    type Prepared = ();
    async fn prepare(
        &self,
        _: &(Uuid, Uuid),
    ) -> Result<(), email_core::scheduled_delivery::PreparationError> {
        Ok(())
    }
    async fn reconcile(&self, _: &(Uuid, Uuid)) -> anyhow::Result<Option<()>> {
        panic!("unexpected reconciliation")
    }
    async fn send_prepared(
        &self,
        _: &(Uuid, Uuid),
        _: (),
    ) -> Result<(), email_core::scheduled_delivery::SubmissionError> {
        self.entered.notify_one();
        self.finish.notified().await;
        Ok(())
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn pending_provider_holds_no_locks_and_duplicate_cannot_release_claim(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::scheduled_delivery::deliver_scheduled;
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    sqlx::query!("UPDATE email_scheduled_messages SET send_time = NOW() - INTERVAL '1 minute' WHERE message_id = $1", message).execute(&pool).await?;
    let claims = ClaimRepo(pool.clone());
    let provider = PendingProvider::default();
    let delivery = deliver_scheduled(&claims, &provider, link, message);
    tokio::pin!(delivery);
    tokio::select! {
        result = &mut delivery => panic!("delivery completed before provider was released: {result:?}"),
        _ = provider.entered.notified() => {},
    }
    for change in [future(), ScheduleChange::Cancel] {
        let caller = actor();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            repo.change_schedule(link, message, &caller, change, None, 0),
        )
        .await?;
        assert!(matches!(result, Err(EmailErr::MessageDeliveryConflict(_))));
    }
    deliver_scheduled(&claims, &provider, link, message).await?;
    let processing = sqlx::query_scalar!(
        "SELECT processing FROM email_scheduled_messages WHERE message_id = $1",
        message
    )
    .fetch_one(&pool)
    .await?;
    assert!(
        processing,
        "duplicate queue item cannot release the pending provider's claim"
    );
    provider.finish.notify_one();
    delivery.await?;
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn legacy_cancel_cannot_change_durable_or_historical_delivery_facts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    let actor = actor();
    repo.change_schedule(link, message, &actor, future(), None, 0)
        .await?;
    for (sent, unconfirmed) in [(true, false), (false, true), (false, false)] {
        sqlx::query!("INSERT INTO email_send_attempts (user_id, link_id, attempt_id, message_id, sent, delivery_unconfirmed) VALUES ($1, $2, $3, $4, $5, $6)", actor.as_ref(), link, Uuid::now_v7(), message, sent, unconfirmed).execute(&pool).await?;
    }
    assert!(matches!(
        repo.change_schedule(link, message, &actor, ScheduleChange::Cancel, None, 0)
            .await,
        Err(EmailErr::MessageDeliveryConflict(_))
    ));
    let rows = sqlx::query!("SELECT sent, delivery_unconfirmed, cancelled FROM email_send_attempts WHERE message_id = $1", message).fetch_all(&pool).await?;
    assert_eq!(rows.len(), 3);
    for row in rows {
        assert!(!row.cancelled);
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn late_provider_upload_cannot_change_a_committed_schedule(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::draft_attachments::{
        AttachmentChange, AttachmentError, DraftAttachmentRepository,
    };
    let (link, draft) = identity();
    let file = Uuid::now_v7();
    let mut admission = pool.begin().await?;
    sqlx::query!(
        "SELECT id FROM email_messages WHERE id=$1 FOR UPDATE",
        draft
    )
    .fetch_one(&mut *admission)
    .await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid()")
        .fetch_one(&mut *admission)
        .await?
        .unwrap();
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let upload = tokio::spawn(async move {
        repo.commit_attachment_change(
            actor().as_ref(),
            link,
            draft,
            AttachmentChange::Upload(email_core::models::AttachmentDraft {
                id: file,
                draft_id: draft,
                file_name: "late.txt".into(),
                content_type: "text/plain".into(),
                sha: "a".repeat(64),
                size: 4,
                s3_key: format!("audit/{file}"),
                upload_pending: false,
                content_id: None,
                is_inline: false,
            }),
            0,
        )
        .await
    });
    wait_for_transaction_waiter(&pool, blocker).await?;
    sqlx::query!("INSERT INTO email_scheduled_messages(link_id,message_id,send_time,sent) VALUES($1,$2,NOW()+INTERVAL '1 hour',false)",link,draft).execute(&mut *admission).await?;
    admission.commit().await?;
    assert!(matches!(
        upload.await?,
        Err(AttachmentError::DeliveryConflict)
    ));
    assert!(
        !sqlx::query_scalar!(
            "SELECT EXISTS(SELECT 1 FROM email_attachments_drafts WHERE id=$1) AS \"exists!\"",
            file
        )
        .fetch_one(&pool)
        .await?
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn scheduled_delivery_keeps_the_latest_invocation_after_request_completion(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let (link, message) = identity();
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();
    for id in [first, second] {
        agent_attribution::context::scope(
            Some(id),
            repo.change_schedule(link, message, &actor(), future(), None, 0),
        )
        .await?;
    }
    assert_eq!(agent_attribution::context::current(), None);
    let scheduled =
        email_db_client::messages::scheduled::get::get_scheduled_message(&pool, link, message)
            .await?
            .unwrap();
    assert_eq!(scheduled.agent_correlation_id, Some(second));
    // A later ordinary SDK schedule must not retain an earlier agent attribution.
    repo.change_schedule(link, message, &actor(), future(), None, 0)
        .await?;
    let scheduled =
        email_db_client::messages::scheduled::get::get_scheduled_message(&pool, link, message)
            .await?
            .unwrap();
    assert_eq!(scheduled.agent_correlation_id, None);
    Ok(())
}
