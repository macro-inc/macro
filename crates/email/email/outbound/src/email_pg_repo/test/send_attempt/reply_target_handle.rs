use super::*;
use email_core::models::ContactInfo;

fn recipient() -> ContactInfo {
    ContactInfo {
        email: "recipient@example.com".into(),
        name: None,
        photo_url: None,
    }
}

fn composed(handle: Uuid, replying_to: Option<Uuid>, body: &str) -> SendSnapshot {
    let mut input = snapshot();
    input.message.db_id = Some(handle);
    input.message.thread_db_id = None;
    input.message.replying_to_id = replying_to;
    input.message.subject = "Handle parent".into();
    input.message.to = vec![recipient()];
    input.message.body_text = Some(body.to_owned());
    input
}

/// Sends a new message under a draft handle the server has never seen, then
/// marks it delivered, as the provider confirmation does.
async fn sent_parent(pool: &Pool<Postgres>, handle: Uuid) -> anyhow::Result<(Uuid, Uuid)> {
    let admitted = service(pool.clone())
        .send_email(
            actor(),
            link(),
            SendAttemptId(macro_uuid::generate_uuid_v7()),
            composed(handle, None, "Parent body"),
        )
        .await?;
    let parent = admitted
        .message_id
        .expect("admitted parent has a message id");
    assert_ne!(parent, handle);
    let thread = sqlx::query_scalar!(
        "UPDATE email_messages SET is_sent = true, is_draft = false WHERE id = $1 RETURNING thread_id",
        parent
    )
    .fetch_one(pool)
    .await?;
    assert_eq!(
        EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone()
            )),
        )
        .message_id_for_client_draft_id(handle, &[link()])
        .await?,
        Some(parent),
        "a delivered message keeps its draft handle"
    );
    Ok((parent, thread))
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_draft"))
)]
async fn a_held_reply_sends_to_its_target_named_by_draft_handle(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let parent_handle = Uuid::new_v4();
    let (parent, thread) = sent_parent(&pool, parent_handle).await?;

    let reply = service(pool.clone())
        .send_email(
            actor(),
            link(),
            SendAttemptId(macro_uuid::generate_uuid_v7()),
            composed(Uuid::new_v4(), Some(parent_handle), "Reply body"),
        )
        .await?;

    assert_eq!(reply.status, SendAttemptStatus::Accepted);
    let stored = sqlx::query!(
        "SELECT replying_to_id, thread_id FROM email_messages WHERE id = $1",
        reply.message_id.expect("admitted reply has a message id")
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(stored.replying_to_id, Some(parent));
    assert_eq!(stored.thread_id, thread);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_draft"))
)]
async fn a_draft_saves_against_a_sent_message_named_by_draft_handle(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let parent_handle = Uuid::new_v4();
    let (parent, thread) = sent_parent(&pool, parent_handle).await?;
    let reply_handle = Uuid::new_v4();

    let saved = service(pool.clone())
        .save_draft_for_user_impl(
            actor(),
            Some(link()),
            composed(reply_handle, Some(parent_handle), "Unsent reply").message,
        )
        .await?;

    assert_eq!(saved.draft.replying_to_id, Some(parent));
    assert_eq!(saved.draft.thread_db_id, thread);
    assert_eq!(saved.draft.body_text.as_deref(), Some("Unsent reply"));
    assert_eq!(
        EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
        )
        .message_id_for_client_draft_id(reply_handle, &[link()])
        .await?,
        Some(saved.draft.db_id)
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_draft"))
)]
async fn an_unknown_or_unshared_reply_target_is_still_not_found(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let parent_handle = Uuid::new_v4();
    sent_parent(&pool, parent_handle).await?;
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
         VALUES ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb', 'macro|outsider@example.com', 'fa-outsider', 'outsider@example.com', 'GMAIL', true)"
    )
    .execute(&pool)
    .await?;
    let service = service(pool);

    let unknown = Uuid::new_v4();
    let result = service
        .save_draft_for_user_impl(
            actor(),
            Some(link()),
            composed(Uuid::new_v4(), Some(unknown), "Unknown target").message,
        )
        .await;
    assert!(matches!(result, Err(EmailErr::MessageNotFound(id)) if id == unknown));

    let outsider = MacroUserIdStr::parse_from_str("macro|outsider@example.com")?;
    let result = service
        .save_draft_for_user_impl(
            outsider,
            None,
            composed(Uuid::new_v4(), Some(parent_handle), "Another user's handle").message,
        )
        .await;
    assert!(matches!(result, Err(EmailErr::MessageNotFound(id)) if id == parent_handle));
    Ok(())
}
