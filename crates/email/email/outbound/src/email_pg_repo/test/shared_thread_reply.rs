use super::*;
use crm_core::service::NoOpCrmService;
use email_core::models::{CreateDraftInput, EmailErr};
use email_core::ports::NoOpEnqueuer;
use email_core::service::EmailServiceImpl;
use email_core::shared_thread_replies::{
    NoSharedThreadReplies, ReplyTargetInboxFuture, SharedThreadReplyAccess,
};
use macro_event_broker_core::NoopMacroEventBroker;
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessAuth, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
    entity_access_core::models::ViewAccessLevel,
};
use {
    frecency_core::services::FrecencyQueryServiceImpl,
    frecency_outbound::postgres::FrecencyPgStorage,
};

/// Grants a reply into `inbox` for any message, as an edit share would.
struct GrantsInbox(Uuid);

impl SharedThreadReplyAccess for GrantsInbox {
    fn reply_target_inbox<'a>(
        &'a self,
        _actor: &'a MacroUserIdStr<'static>,
        _message_id: Uuid,
    ) -> ReplyTargetInboxFuture<'a> {
        let inbox = self.0;
        Box::pin(async move { Ok(Some(inbox)) })
    }
}

fn service(
    pool: Pool<Postgres>,
    shared_thread_replies: impl SharedThreadReplyAccess,
) -> EmailServiceImpl<
    EmailPgRepo,
    FrecencyQueryServiceImpl<FrecencyPgStorage>,
    NoOpEnqueuer,
    NoOpCrmService,
    (),
> {
    EmailServiceImpl::from(email_core::service::EmailServiceParts {
        sender_provider: Arc::new(email_core::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: Arc::new(shared_thread_replies),
        email_repo: EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        ),
        frecency_service: FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(pool)),
        enqueuer: NoOpEnqueuer,
        crm_service: NoOpCrmService,
        entity_access_management_service: (),
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 5,
    })
}

/// A second user with an inbox of their own; user1's thread is shared with them.
async fn insert_recipient_inbox(pool: &Pool<Postgres>) -> anyhow::Result<Uuid> {
    let inbox = Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd")?;
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
         VALUES ($1, 'macro|user2@example.com', 'fa-user-2', 'user2@example.com', 'GMAIL', true, NOW(), NOW())",
        inbox
    )
    .execute(pool)
    .await?;
    Ok(inbox)
}

fn recipient() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user2@example.com").unwrap()
}

fn reply_to(message: Uuid) -> CreateDraftInput {
    CreateDraftInput {
        frozen_signature_html: None,
        draft_generation: 0,
        sender_email: None,
        db_id: None,
        provider_id: None,
        replying_to_id: Some(message),
        provider_thread_id: None,
        thread_db_id: None,
        subject: "Re: Hello World".to_string(),
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("Replying from my own inbox".to_string()),
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: None,
        include_signature: None,
        actor: None,
        draft_client_binding: None,
        thread_client_binding: None,
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn shared_thread_reply_starts_a_thread_in_the_recipients_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner_inbox = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let owner_thread = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let parent = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let recipient_inbox = insert_recipient_inbox(&pool).await?;
    let service = service(pool.clone(), GrantsInbox(owner_inbox));

    let saved = service
        .save_draft_for_user_impl(recipient(), Some(recipient_inbox), reply_to(parent))
        .await?;

    assert_eq!(saved.draft.link_id, recipient_inbox);
    assert_eq!(saved.draft.replying_to_id, Some(parent));
    assert_ne!(saved.draft.thread_db_id, owner_thread);
    assert_eq!(saved.draft.provider_thread_id, None);
    assert_eq!(
        saved.draft.headers_json,
        Some(serde_json::json!([{ "Macro-In-Reply-To": parent.to_string() }]))
    );

    // Saving again (an autosave with the server id) keeps the same reply.
    let mut autosave = reply_to(parent);
    autosave.db_id = Some(saved.draft.db_id);
    autosave.draft_generation = saved.draft.draft_generation;
    let resaved = service
        .save_draft_for_user_impl(recipient(), Some(recipient_inbox), autosave)
        .await?;
    assert_eq!(resaved.draft.db_id, saved.draft.db_id);

    // The owner's thread is untouched.
    let owner_messages = sqlx::query_scalar!(
        "SELECT COUNT(*) AS \"count!\" FROM email_messages WHERE thread_id = $1",
        owner_thread
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(owner_messages, 2);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn shared_thread_reads_only_the_viewers_reply_drafts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner_inbox = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
    let thread_id = uuid::uuid!("11111111-1111-1111-1111-111111111111");
    let parent = uuid::uuid!("ee000001-0000-0000-0000-000000000001");
    let owner_draft = uuid::uuid!("ee000002-0000-0000-0000-000000000002");
    let owner_moved_draft = uuid::uuid!("ee000005-0000-0000-0000-000000000005");
    let reader_inbox = insert_recipient_inbox(&pool).await?;
    let owner = sqlx::query_scalar!(
        "SELECT macro_id FROM email_links WHERE id = $1",
        owner_inbox
    )
    .fetch_one(&pool)
    .await?;
    let service = service(pool, GrantsInbox(owner_inbox));
    let reader_reply = service
        .save_draft_for_user_impl(recipient(), Some(reader_inbox), reply_to(parent))
        .await?
        .draft
        .db_id;

    for (viewer, access, mut expected) in [
        // A thread editor sees their saved reply. Both of the owner's drafts
        // are outside the editor's inbox scope, including the moved reply.
        (recipient(), AccessLevel::Edit, vec![parent, reader_reply]),
        (recipient(), AccessLevel::View, vec![parent]),
        (
            MacroUserIdStr::try_from_email("other@example.com")?,
            AccessLevel::Edit,
            vec![parent],
        ),
        (
            MacroUserIdStr::try_from(owner)?,
            AccessLevel::Owner,
            vec![parent, owner_draft, owner_moved_draft],
        ),
    ] {
        expected.sort_unstable();
        let receipt = EntityAccessReceipt::<ViewAccessLevel>::try_new(
            EntityAccessAuth::Authenticated(viewer),
            Entity {
                entity_type: EntityType::EmailThread,
                entity_id: thread_id.to_string(),
            },
            EntityPermission::AccessLevel {
                access_level: access,
            },
        )?;

        let mut full: Vec<_> = service
            .get_thread_with_messages_impl(receipt.clone(), 0, 20)
            .await?
            .expect("thread exists")
            .messages
            .into_iter()
            .map(|message| message.db_id)
            .collect();
        full.sort_unstable();
        assert_eq!(full, expected, "full page for {access:?}");

        let mut parsed: Vec<_> = service
            .get_thread_parsed_impl(receipt, 0, 20)
            .await?
            .expect("thread exists")
            .messages
            .into_iter()
            .map(|message| message.db_id)
            .collect();
        parsed.sort_unstable();
        assert_eq!(parsed, expected, "parsed page for {access:?}");
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn reply_to_an_unshared_thread_is_not_found(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let parent = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let recipient_inbox = insert_recipient_inbox(&pool).await?;
    let service = service(pool, NoSharedThreadReplies);

    let result = service
        .save_draft_for_user_impl(recipient(), Some(recipient_inbox), reply_to(parent))
        .await;

    assert!(matches!(result, Err(EmailErr::MessageNotFound(id)) if id == parent));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn reply_cannot_adopt_a_draft_planted_for_an_unshared_message(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let parent = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let recipient_inbox = insert_recipient_inbox(&pool).await?;
    let service = service(pool, NoSharedThreadReplies);

    // A draft whose client-written header names a message in another inbox.
    let mut planted = reply_to(parent);
    planted.replying_to_id = None;
    planted.headers_json = Some(serde_json::json!([{ "Macro-In-Reply-To": parent.to_string() }]));
    service
        .save_draft_for_user_impl(recipient(), Some(recipient_inbox), planted)
        .await?;

    let result = service
        .save_draft_for_user_impl(recipient(), Some(recipient_inbox), reply_to(parent))
        .await;

    assert!(matches!(result, Err(EmailErr::MessageNotFound(id)) if id == parent));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn revoked_share_keeps_the_reply_draft_when_switching_inboxes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner_inbox = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let parent = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let recipient_inbox = insert_recipient_inbox(&pool).await?;
    let other_inbox = Uuid::parse_str("dddddddd-0000-0000-0000-00000000000e")?;
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
         VALUES ($1, 'macro|user2@example.com', 'fa-user-2', 'user2-alt@example.com', 'GMAIL', true, NOW(), NOW())",
        other_inbox
    )
    .execute(&pool)
    .await?;
    let saved = service(pool.clone(), GrantsInbox(owner_inbox))
        .save_draft_for_user_impl(recipient(), Some(recipient_inbox), reply_to(parent))
        .await?;

    // The share is revoked, then the recipient picks their other inbox.
    let mut switch = reply_to(parent);
    switch.db_id = Some(saved.draft.db_id);
    switch.draft_generation = saved.draft.draft_generation;
    let result = service(pool.clone(), NoSharedThreadReplies)
        .save_draft_for_user_impl(recipient(), Some(other_inbox), switch)
        .await;

    assert!(matches!(result, Err(EmailErr::MessageNotFound(id)) if id == parent));
    let kept = sqlx::query_scalar!(
        "SELECT link_id FROM email_messages WHERE id = $1",
        saved.draft.db_id
    )
    .fetch_optional(&pool)
    .await?;
    assert_eq!(kept, Some(recipient_inbox));
    Ok(())
}

/// The public thread-messages route's fallback: a viewer the thread was shared
/// with reads its page without the owner's drafts; anyone else reads nothing.
#[cfg(feature = "mailbox")]
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn granted_thread_reads_return_shared_pages_without_drafts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::message_reads::{GrantedThreadReads, SharedThreadReads};

    let thread_id = uuid::uuid!("11111111-1111-1111-1111-111111111111");
    let parent = uuid::uuid!("ee000001-0000-0000-0000-000000000001");
    insert_recipient_inbox(&pool).await?;
    let viewer = recipient();
    sqlx::query!(
        "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'email_thread', $2, 'user', 'view')",
        thread_id,
        viewer.as_ref()
    )
    .execute(&pool)
    .await?;
    let access = entity_access_core::service::EntityAccessServiceImpl::new(
        entity_access_outbound::PgAccessRepository::new(pool.clone()),
    );
    let email = EmailServiceImpl::from(email_core::service::EmailServiceParts {
        sender_provider: Arc::new(email_core::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: Arc::new(NoSharedThreadReplies),
        email_repo: EmailPgRepo::new(
            pool.clone(),
            Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        ),
        frecency_service: FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(pool)),
        enqueuer: NoOpEnqueuer,
        crm_service: NoOpCrmService,
        entity_access_management_service: NoProjectMoves,
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 5,
    });
    let reads = GrantedThreadReads {
        access: &access,
        email: &email,
    };

    let shared = reads
        .shared_thread_messages(viewer.as_ref(), thread_id, 0, 20)
        .await?
        .expect("the share grants view access");
    assert_eq!(
        shared.iter().map(|m| m.db_id).collect::<Vec<_>>(),
        vec![parent]
    );

    assert!(
        reads
            .shared_thread_messages("macro|stranger@example.com", thread_id, 0, 20)
            .await?
            .is_none()
    );
    Ok(())
}

/// Reading a thread never moves it between projects.
#[cfg(feature = "mailbox")]
#[derive(Clone)]
struct NoProjectMoves;

#[cfg(feature = "mailbox")]
impl entity_access_management_core::ports::EntityAccessManagementService for NoProjectMoves {
    async fn add_entity_to_project(
        &self,
        _: &Uuid,
        _: entity_kind::EntityType,
        _: &Uuid,
    ) -> Result<(), entity_access_management_core::models::EntityAccessManagementError> {
        unreachable!("reads never add a thread to a project")
    }

    async fn remove_entity_from_project(
        &self,
        _: &Uuid,
        _: entity_kind::EntityType,
        _: &Uuid,
    ) -> Result<(), entity_access_management_core::models::EntityAccessManagementError> {
        unreachable!("reads never remove a thread from a project")
    }

    async fn move_project(
        &self,
        _: &Uuid,
        _: Option<&Uuid>,
        _: Option<&Uuid>,
    ) -> Result<(), entity_access_management_core::models::EntityAccessManagementError> {
        unreachable!("reads never move a project")
    }
}
