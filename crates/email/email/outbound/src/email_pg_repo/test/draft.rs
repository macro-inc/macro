use super::*;
use chrono::Utc;
use email_core::models::{
    ContactInfo, CreateDraftInput, ParsedAddresses, RecipientType, ResolvedDraftInput, ThreadRow,
    UpsertedContacts, UpsertedRecipient,
};
use sqlx::Row;
use std::time::Duration;

// ── get_simple_message ────────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_simple_message_found(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let msg_id = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let result = repo.get_simple_message(msg_id, &[link_id]).await?;

    let info = result.expect("Message should be found");
    assert_eq!(info.db_id, msg_id);
    assert_eq!(info.link_id, link_id);
    assert_eq!(
        info.thread_db_id,
        Uuid::parse_str("11111111-1111-1111-1111-111111111111")?
    );
    assert_eq!(
        info.provider_thread_id.as_deref(),
        Some("provider-thread-1")
    );
    assert!(info.is_sent);
    assert!(!info.is_draft);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_simple_message_wrong_link_id(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let msg_id = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let wrong_link = Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")?;
    let result = repo.get_simple_message(msg_id, &[wrong_link]).await?;

    assert!(result.is_none(), "Wrong link_id should return None");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_simple_message_across_inboxes(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let msg_id = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let owning_link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let other_link = Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")?;
    let result = repo
        .get_simple_message(msg_id, &[other_link, owning_link])
        .await?;

    let info = result.expect("Message should be found across the accessible inboxes");
    assert_eq!(
        info.link_id, owning_link,
        "Should report the inbox the message actually lives in"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_simple_message_not_found(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let missing = Uuid::parse_str("99999999-9999-9999-9999-999999999999")?;
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let result = repo.get_simple_message(missing, &[link_id]).await?;

    assert!(result.is_none());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_simple_message_draft_with_headers(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let msg_id = Uuid::parse_str("ee000002-0000-0000-0000-000000000002")?;
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let result = repo.get_simple_message(msg_id, &[link_id]).await?;

    let info = result.expect("Draft should be found");
    assert!(info.is_draft);
    assert!(!info.is_sent);
    assert!(info.headers_json.is_some(), "Headers should be present");

    Ok(())
}

// ── get_draft_replying_to ─────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_draft_replying_to_found(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let replying_to = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let result = repo.get_draft_replying_to(link_id, replying_to).await?;

    let info = result.expect("Should find the draft replying to msg1");
    assert_eq!(
        info.db_id,
        Uuid::parse_str("ee000002-0000-0000-0000-000000000002")?
    );
    assert!(info.is_draft);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_draft_replying_to_not_found(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let no_reply = Uuid::parse_str("ee000003-0000-0000-0000-000000000003")?;
    let result = repo.get_draft_replying_to(link_id, no_reply).await?;

    assert!(result.is_none(), "No draft replies to msg3");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_get_draft_replying_to_wrong_link(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let wrong_link = Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")?;
    let replying_to = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let result = repo.get_draft_replying_to(wrong_link, replying_to).await?;

    assert!(result.is_none(), "Wrong link_id should find nothing");

    Ok(())
}

// ── delete_draft_message ──────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_delete_draft_message_keeps_nonempty_thread(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let draft_id = Uuid::parse_str("ee000002-0000-0000-0000-000000000002")?;
    let thread_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;

    let deletion = repo
        .delete_draft_message(draft_id, thread_id, &[link_id], None, 0)
        .await?
        .expect("the draft should be deleted");
    assert!(
        !deletion.thread_deleted,
        "a thread that still has messages should not be reported deleted"
    );

    assert!(
        repo.get_simple_message(draft_id, &[link_id])
            .await?
            .is_none(),
        "the draft message should be deleted"
    );
    assert!(
        repo.thread_by_id(thread_id).await?.is_some(),
        "a thread that still has messages should be kept"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_delete_draft_message_removes_empty_thread(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let draft_id = Uuid::parse_str("ee000004-0000-0000-0000-000000000004")?;
    let thread_id = Uuid::parse_str("33333333-3333-3333-3333-333333333333")?;
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;

    let deletion = repo
        .delete_draft_message(draft_id, thread_id, &[link_id], None, 0)
        .await?
        .expect("the draft should be deleted");
    assert!(
        deletion.thread_deleted,
        "emptying the thread should be reported"
    );

    assert!(
        repo.thread_by_id(thread_id).await?.is_none(),
        "a thread left with no messages should be deleted"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_delete_draft_message_rejects_sent_message(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    // ee000003 is a sent message, not a draft; deleting it must not succeed.
    let sent_id = Uuid::parse_str("ee000003-0000-0000-0000-000000000003")?;
    let thread_id = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;

    assert!(
        repo.delete_draft_message(sent_id, thread_id, &[link_id], None, 0)
            .await?
            .is_none(),
        "deleting a non-draft should match nothing and leave it intact"
    );
    assert!(
        repo.get_simple_message(sent_id, &[link_id])
            .await?
            .is_some(),
        "the sent message must survive"
    );
    assert!(
        repo.thread_by_id(thread_id).await?.is_some(),
        "the thread of a non-draft must be untouched"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_delete_draft_message_rejects_foreign_link_scope(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    // The draft exists, but the caller's link scope doesn't include its
    // inbox: the WHERE-clause guard must match nothing and leave the row —
    // this is the enforcement a raced validation read falls back on.
    let draft_id = Uuid::parse_str("ee000002-0000-0000-0000-000000000002")?;
    let thread_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let owner_link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let foreign_link = Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")?;

    assert!(
        repo.delete_draft_message(draft_id, thread_id, &[foreign_link], None, 0)
            .await?
            .is_none(),
        "a delete outside the caller's inboxes must match nothing"
    );
    assert!(
        repo.get_simple_message(draft_id, &[owner_link])
            .await?
            .is_some(),
        "the draft must survive a foreign-scoped delete"
    );

    Ok(())
}

// ── cross_inbox_reply_drafts ──────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_cross_inbox_reply_drafts(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let msg1 = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let thread1 = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let own_link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let alt_link = Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc")?;
    let alt_thread = Uuid::parse_str("cccccccc-0000-0000-0000-0000000000c4")?;
    let moved_draft = Uuid::parse_str("ee000005-0000-0000-0000-000000000005")?;

    // The reply draft moved to the alt inbox is found, but the same-thread draft
    // (ee000002 in thread1) is excluded.
    let found = repo
        .cross_inbox_reply_drafts(&[msg1], &[own_link, alt_link], thread1)
        .await?;
    assert_eq!(
        found.len(),
        1,
        "should surface only the moved cross-inbox draft"
    );
    assert_eq!(found[0].db_id, moved_draft);
    assert_eq!(found[0].link_id, alt_link);

    // Without the alt inbox in scope, nothing is returned (same-thread draft excluded).
    let none = repo
        .cross_inbox_reply_drafts(&[msg1], &[own_link], thread1)
        .await?;
    assert!(
        none.is_empty(),
        "same-thread drafts and inaccessible inboxes must be excluded"
    );

    sqlx::query!(
        "UPDATE email_messages SET provider_id = 'outlook-moved-draft' WHERE id = $1",
        moved_draft,
    )
    .execute(&pool)
    .await?;

    assert!(
        repo.cross_inbox_reply_drafts(&[msg1], &[own_link, alt_link], thread1)
            .await?
            .is_empty(),
        "a provider draft without a Macro draft record is excluded"
    );

    // Outlook binds the same Macro message and thread when it creates the copy.
    sqlx::query!(
        "UPDATE email_threads SET provider_id = 'outlook-moved-thread' WHERE id = $1",
        alt_thread,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_mailbox_drafts (message_id, link_id, generation, actor_id,
                                          desired_content, provider_id, state)
        SELECT m.id, m.link_id, l.sync_generation, l.macro_id, '{}', m.provider_id, 'synced'
        FROM email_messages m JOIN email_links l ON l.id = m.link_id
        WHERE m.id = $1
        "#,
        moved_draft,
    )
    .execute(&pool)
    .await?;

    let found = repo
        .cross_inbox_reply_drafts(&[msg1], &[own_link, alt_link], thread1)
        .await?;
    assert_eq!(found.len(), 1, "show the moved draft once after sync");
    assert_eq!(found[0].db_id, moved_draft);

    let native = repo
        .messages_by_thread_id_paginated(alt_thread, 0, 20)
        .await?;
    assert_eq!(native.len(), 1);
    assert_eq!(native[0].db_id, moved_draft);
    let additional = repo
        .cross_inbox_reply_drafts(&[msg1], &[alt_link], alt_thread)
        .await?;
    assert!(
        additional.is_empty(),
        "the draft is already in its own thread"
    );

    sqlx::query!(
        "UPDATE email_mailbox_drafts SET delete_requested = TRUE WHERE message_id = $1",
        moved_draft,
    )
    .execute(&pool)
    .await?;
    assert!(
        repo.cross_inbox_reply_drafts(&[msg1], &[own_link, alt_link], thread1)
            .await?
            .is_empty(),
        "a provider-backed draft pending deletion is excluded"
    );
    Ok(())
}

// ── upsert_contacts ───────────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_upsert_contacts_existing_contacts(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let addresses = ParsedAddresses {
        from_email: "alice@example.com".to_string(),
        from_name: Some("Alice Smith".to_string()),
        to: vec![ContactInfo {
            email: "bob@example.com".to_string(),
            name: Some("Bob Jones".to_string()),
            photo_url: None,
        }],
        cc: vec![],
        bcc: vec![],
    };

    let result = repo.upsert_contacts(link_id, addresses).await?;

    assert!(
        result.from_contact_id.is_some(),
        "Alice should have a contact ID"
    );
    assert_eq!(
        result.from_contact_id,
        Some(Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?)
    );
    assert_eq!(result.recipients.len(), 1);
    assert_eq!(
        result.recipients[0].contact_id,
        Uuid::parse_str("c0000002-0000-0000-0000-000000000002")?
    );
    assert_eq!(result.recipients[0].recipient_type, RecipientType::To);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_upsert_contacts_new_contact(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let addresses = ParsedAddresses {
        from_email: "alice@example.com".to_string(),
        from_name: None,
        to: vec![ContactInfo {
            email: "newuser@example.com".to_string(),
            name: Some("New User".to_string()),
            photo_url: None,
        }],
        cc: vec![],
        bcc: vec![],
    };

    let result = repo.upsert_contacts(link_id, addresses).await?;

    assert!(result.from_contact_id.is_some());
    assert_eq!(result.recipients.len(), 1);
    // New contact should have been created with a new UUID
    assert_ne!(
        result.recipients[0].contact_id,
        Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?
    );
    assert_eq!(result.recipients[0].recipient_type, RecipientType::To);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
#[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
async fn test_upsert_contacts_fills_missing_name(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    // carol has no name in the fixture
    let addresses = ParsedAddresses {
        from_email: "carol@example.com".to_string(),
        from_name: Some("Carol White".to_string()),
        to: vec![],
        cc: vec![],
        bcc: vec![],
    };

    let result = repo.upsert_contacts(link_id, addresses).await?;
    assert!(result.from_contact_id.is_some());

    // Verify the name was updated using non-macro query
    let row = sqlx::query("SELECT name FROM email_contacts WHERE id = $1")
        .bind(Uuid::parse_str("c0000003-0000-0000-0000-000000000003")?)
        .fetch_one(&pool)
        .await?;

    let name: Option<String> = row.get("name");
    assert_eq!(name.as_deref(), Some("Carol White"));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_upsert_contacts_mixed_to_cc_bcc(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let addresses = ParsedAddresses {
        from_email: "alice@example.com".to_string(),
        from_name: None,
        to: vec![ContactInfo {
            email: "bob@example.com".to_string(),
            name: None,
            photo_url: None,
        }],
        cc: vec![ContactInfo {
            email: "carol@example.com".to_string(),
            name: None,
            photo_url: None,
        }],
        bcc: vec![ContactInfo {
            email: "newbcc@example.com".to_string(),
            name: Some("BCC User".to_string()),
            photo_url: None,
        }],
    };

    let result = repo.upsert_contacts(link_id, addresses).await?;

    assert_eq!(result.recipients.len(), 3);
    assert_eq!(result.recipients[0].recipient_type, RecipientType::To);
    assert_eq!(result.recipients[1].recipient_type, RecipientType::Cc);
    assert_eq!(result.recipients[2].recipient_type, RecipientType::Bcc);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_upsert_contacts_case_insensitive(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let addresses = ParsedAddresses {
        from_email: "ALICE@EXAMPLE.COM".to_string(),
        from_name: None,
        to: vec![ContactInfo {
            email: "Bob@Example.COM".to_string(),
            name: None,
            photo_url: None,
        }],
        cc: vec![],
        bcc: vec![],
    };

    let result = repo.upsert_contacts(link_id, addresses).await?;

    // Should resolve to the same existing contacts despite different casing
    assert_eq!(
        result.from_contact_id,
        Some(Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?)
    );
    assert_eq!(
        result.recipients[0].contact_id,
        Uuid::parse_str("c0000002-0000-0000-0000-000000000002")?
    );

    Ok(())
}

// ── insert_draft_message ──────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
#[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
async fn test_insert_draft_message_into_existing_thread(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread_db_id = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    let message_db_id = Uuid::parse_str("dd000001-0000-0000-0000-000000000001")?;
    let from_contact_id = Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?;
    let to_contact_id = Uuid::parse_str("c0000002-0000-0000-0000-000000000002")?;

    let input = ResolvedDraftInput {
        draft_generation: 0,
        db_id: message_db_id,
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: Some("provider-thread-2".to_string()),
        thread_db_id,
        subject: "Test draft".to_string(),
        from_name: None,
        to: vec![ContactInfo {
            email: "bob@example.com".to_string(),
            name: Some("Bob".to_string()),
            photo_url: None,
        }],
        cc: vec![],
        bcc: vec![],
        body_text: Some("Hello".to_string()),
        body_html: Some("<p>Hello</p>".to_string()),
        body_macro: None,
        headers_json: None,
        send_time: None,
        actor_id: None,
        draft_client_id: None,
        thread_client_id: None,
    };

    let contacts = UpsertedContacts {
        from_contact_id: Some(from_contact_id),
        recipients: vec![UpsertedRecipient {
            contact_id: to_contact_id,
            name: Some("Bob".to_string()),
            recipient_type: RecipientType::To,
        }],
    };

    repo.insert_message(&input, &contacts, link_id, None, true)
        .await?;

    // Verify the message was inserted
    let msg = sqlx::query(
        "SELECT thread_id, subject, is_draft, body_text FROM email_messages WHERE id = $1",
    )
    .bind(message_db_id)
    .fetch_one(&pool)
    .await?;

    assert_eq!(msg.get::<Uuid, _>("thread_id"), thread_db_id);
    assert_eq!(
        msg.get::<Option<String>, _>("subject").as_deref(),
        Some("Test draft")
    );
    assert!(msg.get::<bool, _>("is_draft"));
    assert_eq!(
        msg.get::<Option<String>, _>("body_text").as_deref(),
        Some("Hello")
    );

    // Verify recipients were inserted
    let recip_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM email_message_recipients WHERE message_id = $1")
            .bind(message_db_id)
            .fetch_one(&pool)
            .await?;

    assert_eq!(recip_count, 1);

    // Verify user history was upserted
    let history_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM email_user_history WHERE link_id = $1 AND thread_id = $2",
    )
    .bind(link_id)
    .bind(thread_db_id)
    .fetch_one(&pool)
    .await?;

    assert_eq!(history_count, 1, "User history should be created");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
#[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
async fn test_insert_draft_message_with_new_thread(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let new_thread_id = Uuid::parse_str("44444444-4444-4444-4444-444444444444")?;
    let message_db_id = Uuid::parse_str("dd000002-0000-0000-0000-000000000002")?;
    let from_contact_id = Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?;

    let input = ResolvedDraftInput {
        draft_generation: 0,
        db_id: message_db_id,
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id: new_thread_id,
        subject: "Brand new thread draft".to_string(),
        from_name: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("New thread body".to_string()),
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: None,
        actor_id: None,
        draft_client_id: None,
        thread_client_id: None,
    };

    let contacts = UpsertedContacts {
        from_contact_id: Some(from_contact_id),
        recipients: vec![],
    };

    let new_thread = ThreadRow {
        db_id: new_thread_id,
        provider_id: None,
        link_id,
        inbox_visible: true,
        is_read: true,
        has_received_mail: false,
        latest_inbound_message_ts: None,
        latest_outbound_message_ts: None,
        latest_non_spam_message_ts: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        project_id: None,
    };

    repo.insert_message(&input, &contacts, link_id, Some(new_thread), true)
        .await?;

    // Verify the thread was created
    let thread_link: Uuid = sqlx::query_scalar("SELECT link_id FROM email_threads WHERE id = $1")
        .bind(new_thread_id)
        .fetch_one(&pool)
        .await?;

    assert_eq!(thread_link, link_id);

    // Verify the message references the new thread
    let msg_thread: Uuid = sqlx::query_scalar("SELECT thread_id FROM email_messages WHERE id = $1")
        .bind(message_db_id)
        .fetch_one(&pool)
        .await?;

    assert_eq!(msg_thread, new_thread_id);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_autosave_ignores_send_time_but_immediate_send_preserves_undo_schedule(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread_db_id = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    let message_db_id = Uuid::parse_str("dd000003-0000-0000-0000-000000000003")?;
    let send_time =
        chrono::DateTime::parse_from_rfc3339("2025-06-01T12:00:00Z")?.with_timezone(&Utc);

    let input = ResolvedDraftInput {
        draft_generation: 0,
        db_id: message_db_id,
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id,
        subject: "Scheduled draft".to_string(),
        from_name: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: None,
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: Some(send_time),
        actor_id: None,
        draft_client_id: None,
        thread_client_id: None,
    };

    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };

    repo.insert_message(&input, &contacts, link_id, None, true)
        .await?;

    let absent = sqlx::query!(
        "SELECT send_time FROM email_scheduled_messages WHERE message_id = $1",
        message_db_id
    )
    .fetch_optional(&pool)
    .await?;
    assert!(
        absent.is_none(),
        "ordinary autosave cannot commit a schedule"
    );

    repo.insert_message(&input, &contacts, link_id, None, false)
        .await?;
    let row = sqlx::query!(
        "SELECT send_time, sent FROM email_scheduled_messages WHERE message_id = $1",
        message_db_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(row.send_time, send_time);
    assert!(!row.sent);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_insert_draft_message_upsert_existing(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread_db_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    // Re-use the existing draft message ID (msg2)
    let message_db_id = Uuid::parse_str("ee000002-0000-0000-0000-000000000002")?;
    let timestamps_before = repo
        .message_timestamps(message_db_id, link_id)
        .await?
        .unwrap();
    assert!(
        repo.message_timestamps(message_db_id, Uuid::nil())
            .await?
            .is_none()
    );
    repo.insert_message_labels_batch(&[message_db_id], "INBOX", link_id)
        .await?;
    sqlx::query!(
        "UPDATE email_messages SET has_attachments = true WHERE id = $1",
        message_db_id
    )
    .execute(&pool)
    .await?;
    let thread_before = repo
        .thread_by_id(thread_db_id)
        .await?
        .expect("draft thread should exist");

    tokio::time::sleep(Duration::from_millis(10)).await;

    let input = ResolvedDraftInput {
        draft_generation: 0,
        db_id: message_db_id,
        provider_id: None,
        replying_to_id: Some(Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?),
        provider_thread_id: Some("provider-thread-1".to_string()),
        thread_db_id,
        subject: "Updated draft subject".to_string(),
        from_name: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("Updated body".to_string()),
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: None,
        actor_id: None,
        draft_client_id: None,
        thread_client_id: None,
    };

    let contacts = UpsertedContacts {
        from_contact_id: Some(Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?),
        recipients: vec![],
    };

    repo.insert_message(&input, &contacts, link_id, None, true)
        .await?;

    // Verify the message was updated (not duplicated)
    let row = sqlx::query!(
        "SELECT subject, body_text, has_attachments FROM email_messages WHERE id = $1",
        message_db_id
    )
    .fetch_one(&pool)
    .await?;

    assert_eq!(row.subject.as_deref(), Some("Updated draft subject"));
    assert_eq!(row.body_text.as_deref(), Some("Updated body"));
    assert!(
        row.has_attachments,
        "editing a draft must preserve its attachment flag"
    );
    let timestamps_after = repo
        .message_timestamps(message_db_id, link_id)
        .await?
        .unwrap();
    assert_eq!(timestamps_after.created_at, timestamps_before.created_at);
    assert!(timestamps_after.updated_at > timestamps_before.updated_at);
    let labels = repo
        .labels_by_message_ids(&[message_db_id], Some(&inbox_owner(&repo.pool).await))
        .await?;
    assert_eq!(labels[&message_db_id][0].provider_label_id, "INBOX");

    let thread_after = repo
        .thread_by_id(thread_db_id)
        .await?
        .expect("draft thread should still exist");
    assert!(
        thread_after.updated_at > thread_before.updated_at,
        "editing an existing draft should advance its thread timestamp"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
#[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
async fn test_insert_draft_message_updates_thread_metadata(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread_db_id = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    let message_db_id = Uuid::parse_str("dd000004-0000-0000-0000-000000000004")?;

    // Insert a macro draft (no provider_id, is_draft=true) into the thread
    let input = ResolvedDraftInput {
        draft_generation: 0,
        db_id: message_db_id,
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id,
        subject: "Metadata test draft".to_string(),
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
    };

    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };

    repo.insert_message(&input, &contacts, link_id, None, true)
        .await?;

    // Thread should now be inbox_visible because it has a macro draft
    let row = sqlx::query("SELECT inbox_visible FROM email_threads WHERE id = $1")
        .bind(thread_db_id)
        .fetch_one(&pool)
        .await?;

    assert!(
        row.get::<bool, _>("inbox_visible"),
        "Thread with macro draft should be inbox_visible"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
#[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
async fn test_insert_message_with_is_draft_false(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread_db_id = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    let message_db_id = Uuid::parse_str("dd000005-0000-0000-0000-000000000005")?;
    let from_contact_id = Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?;

    let input = ResolvedDraftInput {
        draft_generation: 0,
        db_id: message_db_id,
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id,
        subject: "Sent message".to_string(),
        from_name: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("This is a sent message".to_string()),
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: None,
        actor_id: None,
        draft_client_id: None,
        thread_client_id: None,
    };

    let contacts = UpsertedContacts {
        from_contact_id: Some(from_contact_id),
        recipients: vec![],
    };

    repo.insert_message(&input, &contacts, link_id, None, false)
        .await?;

    // Verify the message was inserted with is_draft = false
    let row = sqlx::query("SELECT is_draft, is_sent FROM email_messages WHERE id = $1")
        .bind(message_db_id)
        .fetch_one(&pool)
        .await?;

    assert!(
        !row.get::<bool, _>("is_draft"),
        "Message should have is_draft = false"
    );

    Ok(())
}

// ── client-handle mappings / owner-guarded upsert ───────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_client_handle_bindings_resolve_scoped_and_cascade(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let other_link = Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")?;
    let draft_id = Uuid::parse_str("ee000002-0000-0000-0000-000000000002")?;
    let thread_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let draft_handle = Uuid::parse_str("c11e0001-0000-0000-0000-000000000001")?;
    let thread_handle = Uuid::parse_str("c11e0002-0000-0000-0000-000000000002")?;

    // A save carrying unbound client handles binds them to the settled rows
    // inside the insert transaction.
    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };
    let mut input = resolved_input(draft_id, thread_id);
    input.subject = "Bound".to_string();
    input.draft_client_id = Some(draft_handle);
    input.thread_client_id = Some(thread_handle);
    assert!(
        repo.insert_message(&input, &contacts, link, None, true)
            .await?
            .is_some()
    );

    // Lookups are scoped to the caller's inboxes: the owner resolves, and an
    // unrelated inbox sees nothing — identical handles never interact.
    assert_eq!(
        repo.message_id_for_client_draft_id(draft_handle, &[link])
            .await?,
        Some(draft_id)
    );
    assert_eq!(
        repo.thread_id_for_client_thread_id(thread_handle, &[link])
            .await?,
        Some(thread_id)
    );
    assert_eq!(
        repo.message_id_for_client_draft_id(draft_handle, &[other_link])
            .await?,
        None
    );
    assert_eq!(
        repo.thread_id_for_client_thread_id(thread_handle, &[other_link])
            .await?,
        None
    );

    // Deleting the draft cascades its binding away.
    repo.delete_draft_message(draft_id, thread_id, &[link], None, 0)
        .await?
        .expect("the draft should be deleted");
    assert_eq!(
        repo.message_id_for_client_draft_id(draft_handle, &[link])
            .await?,
        None
    );

    Ok(())
}

/// Build the input + new thread a first save of `handle` hands the repo: its
/// own freshly minted message and thread, because its resolution read saw no
/// binding for the handle.
fn first_save_of(
    handle: Uuid,
    link_id: Uuid,
    subject: &str,
) -> (ResolvedDraftInput, ThreadRow, Uuid) {
    let message_db_id = macro_uuid::generate_uuid_v7();
    let thread_db_id = macro_uuid::generate_uuid_v7();
    let mut input = resolved_input(message_db_id, thread_db_id);
    input.subject = subject.to_string();
    input.draft_client_id = Some(handle);
    let thread = ThreadRow {
        db_id: thread_db_id,
        provider_id: None,
        link_id,
        inbox_visible: true,
        is_read: true,
        has_received_mail: false,
        latest_inbound_message_ts: None,
        latest_outbound_message_ts: None,
        latest_non_spam_message_ts: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        project_id: None,
    };
    (input, thread, message_db_id)
}

async fn message_exists(pool: &Pool<Postgres>, id: Uuid) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM email_messages WHERE id = $1) AS "exists!""#,
        id
    )
    .fetch_one(pool)
    .await?)
}

async fn thread_exists(pool: &Pool<Postgres>, id: Uuid) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM email_threads WHERE id = $1) AS "exists!""#,
        id
    )
    .fetch_one(pool)
    .await?)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_concurrent_first_saves_of_one_handle_settle_on_one_row(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let handle = Uuid::parse_str("c11e0003-0000-0000-0000-000000000003")?;
    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };

    // Two saves of one client handle in flight at once, each having missed the
    // other's uncommitted binding and minted a full message + thread of its
    // own. The handle lock decides one winner; the loser adopts its row.
    let (input_a, thread_a, message_a) = first_save_of(handle, link, "save a");
    let (input_b, thread_b, message_b) = first_save_of(handle, link, "save b");
    let (a, b) = futures::future::join(
        repo.insert_message(&input_a, &contacts, link, Some(thread_a.clone()), true),
        repo.insert_message(&input_b, &contacts, link, Some(thread_b.clone()), true),
    )
    .await;

    let a = a?.expect("the first save should apply");
    let b = b?.expect("the second save should apply");
    assert_eq!(
        a, b,
        "concurrent saves of one handle must settle on one message and thread"
    );

    // Only the settled row set exists: the loser never created a duplicate.
    let (winner_message, loser_message) = if a.message_db_id == message_a {
        (message_a, message_b)
    } else {
        (message_b, message_a)
    };
    let (winner_thread, loser_thread) = if a.thread_db_id == thread_a.db_id {
        (thread_a.db_id, thread_b.db_id)
    } else {
        (thread_b.db_id, thread_a.db_id)
    };
    assert_eq!(a.message_db_id, winner_message);
    assert_eq!(a.thread_db_id, winner_thread);
    assert!(
        !message_exists(&pool, loser_message).await?,
        "the losing save must not leave an orphaned message"
    );
    assert!(
        !thread_exists(&pool, loser_thread).await?,
        "the losing save must not leave an orphaned thread"
    );

    // The handle names the settled row, so later saves keep converging on it.
    assert_eq!(
        repo.message_id_for_client_draft_id(handle, &[link]).await?,
        Some(winner_message)
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_save_racing_a_committed_binding_adopts_it(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let handle = Uuid::parse_str("c11e0004-0000-0000-0000-000000000004")?;
    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };

    let (input_a, thread_a, message_a) = first_save_of(handle, link, "winner");
    let a = repo
        .insert_message(&input_a, &contacts, link, Some(thread_a.clone()), true)
        .await?
        .expect("the winning save should apply");

    // A save whose resolution read predates that commit still carries its own
    // minted ids. The in-transaction re-read redirects it onto the bound row.
    let (input_b, thread_b, _) = first_save_of(handle, link, "adopter");
    let b = repo
        .insert_message(&input_b, &contacts, link, Some(thread_b.clone()), true)
        .await?
        .expect("the adopting save should apply");

    assert_eq!(a, b, "the later save must adopt the bound row");
    assert!(
        !thread_exists(&pool, thread_b.db_id).await?,
        "the adopted save's own thread must never be created"
    );

    // It updated the bound row rather than inserting alongside it.
    let subject = sqlx::query_scalar!(
        "SELECT subject FROM email_messages WHERE id = $1",
        message_a
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(subject.as_deref(), Some("adopter"));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_client_handle_replay_cannot_replace_a_scheduled_or_sent_winner(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::scheduled::{EmailSchedulingRepo, ScheduleChange};

    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let handle = macro_uuid::generate_uuid_v7();
    let actor = MacroUserIdStr::parse_from_str("macro|user1@test.com")?;
    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };
    let (winner, winner_thread, winner_id) = first_save_of(handle, link, "confirmed content");
    repo.insert_message(&winner, &contacts, link, Some(winner_thread), true)
        .await?
        .expect("the first save applies");
    repo.change_schedule(
        link,
        winner_id,
        &actor,
        ScheduleChange::Set(Utc::now() + chrono::Duration::hours(1)),
        None,
        0,
    )
    .await?;

    // This queued save was captured before the first save confirmed its IDs.
    let (replay, replay_thread, replay_id) = first_save_of(handle, link, "stale queued content");
    assert!(matches!(
        repo.insert_message(&replay, &contacts, link, Some(replay_thread.clone()), true)
            .await,
        Err(EmailErr::MessageDeliveryConflict(id)) if id == winner_id
    ));
    assert!(!message_exists(&pool, replay_id).await?);
    assert!(!thread_exists(&pool, replay_thread.db_id).await?);
    assert_eq!(
        repo.message_id_for_client_draft_id(handle, &[link]).await?,
        Some(winner_id)
    );
    let subject = sqlx::query_scalar!(
        "SELECT subject FROM email_messages WHERE id = $1",
        winner_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(subject.as_deref(), Some("confirmed content"));

    sqlx::query!(
        "UPDATE email_messages SET is_sent = true, is_draft = false WHERE id = $1",
        winner_id
    )
    .execute(&pool)
    .await?;
    assert!(
        repo.insert_message(&replay, &contacts, link, Some(replay_thread.clone()), true)
            .await?
            .is_none()
    );
    assert!(!message_exists(&pool, replay_id).await?);
    assert!(!thread_exists(&pool, replay_thread.db_id).await?);
    Ok(())
}

// A handle can name a binding under more than one accessible inbox when a
// move's cascade did not land, and the lookup breaks that tie by recency. A
// rebind has to count as the newest binding, or the handle keeps resolving to
// the inbox the draft was moved away from.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_rebinding_a_handle_wins_the_cross_inbox_recency_tie(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let link_a = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let link_b = Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc")?;
    let both = [link_a, link_b];
    let draft_handle = Uuid::parse_str("c11e0005-0000-0000-0000-000000000005")?;
    let thread_handle = Uuid::parse_str("c11e0006-0000-0000-0000-000000000006")?;
    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };

    let save = async |link_id: Uuid, subject: &str| {
        let (mut input, thread, _) = first_save_of(draft_handle, link_id, subject);
        input.thread_client_id = Some(thread_handle);
        repo.insert_message(&input, &contacts, link_id, Some(thread), true)
            .await
    };

    // Bound under B, then under A: A is the newer binding, so it wins.
    let b = save(link_b, "in b")
        .await?
        .expect("the B save should apply");
    let a = save(link_a, "in a")
        .await?
        .expect("the A save should apply");
    assert_eq!(
        repo.message_id_for_client_draft_id(draft_handle, &both)
            .await?,
        Some(a.message_db_id)
    );

    // Bound back under B. This re-points the existing B row rather than
    // inserting one, so its recency has to be refreshed for B to win again.
    let b_again = save(link_b, "back in b")
        .await?
        .expect("the rebind applies");
    assert_eq!(
        b_again, b,
        "the rebind should settle on B's existing row, not a third one"
    );
    assert_eq!(
        repo.message_id_for_client_draft_id(draft_handle, &both)
            .await?,
        Some(b.message_db_id),
        "the rebind must outrank the older binding under A"
    );
    assert_eq!(
        repo.thread_id_for_client_thread_id(thread_handle, &both)
            .await?,
        Some(b.thread_db_id),
        "the thread mapping breaks the tie the same way"
    );

    Ok(())
}

fn resolved_input(db_id: Uuid, thread_db_id: Uuid) -> ResolvedDraftInput {
    ResolvedDraftInput {
        draft_generation: 0,
        db_id,
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id,
        subject: "Overwritten".to_string(),
        from_name: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("attacker content".to_string()),
        body_html: Some("<p>attacker content</p>".to_string()),
        body_macro: None,
        headers_json: None,
        send_time: None,
        actor_id: None,
        draft_client_id: None,
        thread_client_id: None,
    }
}

async fn message_snapshot(
    pool: &Pool<Postgres>,
    id: Uuid,
) -> anyhow::Result<(Uuid, Option<String>, Option<String>, bool, bool)> {
    let row = sqlx::query(
        "SELECT link_id, subject, body_text, is_sent, is_draft FROM email_messages WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok((
        row.get::<Uuid, _>("link_id"),
        row.get::<Option<String>, _>("subject"),
        row.get::<Option<String>, _>("body_text"),
        row.get::<bool, _>("is_sent"),
        row.get::<bool, _>("is_draft"),
    ))
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_upsert_guard_rejects_cross_inbox_overwrite(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    // A draft owned by the cccc inbox; the write is issued from aaaa. The
    // IDs reaching the upsert come from validated reads, but reads race —
    // the conflict clause, not the read, is what must hold the line.
    let victim = Uuid::parse_str("ee000005-0000-0000-0000-000000000005")?;
    let attacker_link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let attacker_thread = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;

    let before = message_snapshot(&pool, victim).await?;

    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };
    let applied = repo
        .insert_message(
            &resolved_input(victim, attacker_thread),
            &contacts,
            attacker_link,
            None,
            true,
        )
        .await?;

    assert!(
        applied.is_none(),
        "owner guard must reject a cross-inbox overwrite"
    );
    let after = message_snapshot(&pool, victim).await?;
    assert_eq!(before, after, "victim row must be untouched");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_upsert_guard_rejects_sent_message_overwrite(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    // Same inbox, but the row is a sent message — no draft save may rewrite it.
    let victim = Uuid::parse_str("ee000001-0000-0000-0000-000000000001")?;
    let link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;

    let before = message_snapshot(&pool, victim).await?;

    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };
    let applied = repo
        .insert_message(&resolved_input(victim, thread), &contacts, link, None, true)
        .await?;

    assert!(
        applied.is_none(),
        "owner guard must reject rewriting a sent message"
    );
    let after = message_snapshot(&pool, victim).await?;
    assert_eq!(before, after, "sent message must be untouched");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn test_insert_message_reports_applied_on_create(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let fresh_id = Uuid::parse_str("dd000002-0000-0000-0000-000000000002")?;

    let contacts = UpsertedContacts {
        from_contact_id: None,
        recipients: vec![],
    };
    let applied = repo
        .insert_message(
            &resolved_input(fresh_id, thread),
            &contacts,
            link,
            None,
            true,
        )
        .await?;

    assert!(applied.is_some(), "a fresh unclaimed id inserts normally");

    Ok(())
}

/// The addresses `document_email_participants` lists for `document`.
async fn document_participants(
    pool: &Pool<Postgres>,
    document: &str,
) -> anyhow::Result<std::collections::BTreeSet<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT address FROM document_email_participants WHERE document_id = $1",
        document,
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect())
}

/// Saving a draft again from another sender updates `from_contact_id` on
/// conflict, which records the new sender for a document linked to one of
/// the draft's attachments.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn saving_a_draft_from_a_new_sender_records_it_for_linked_documents(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(pool.clone());
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let thread_db_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let message_db_id = Uuid::parse_str("ee000002-0000-0000-0000-000000000002")?;
    let alice = Uuid::parse_str("c0000001-0000-0000-0000-000000000001")?;
    let bob = UpsertedRecipient {
        contact_id: Uuid::parse_str("c0000002-0000-0000-0000-000000000002")?,
        name: None,
        recipient_type: RecipientType::To,
    };
    let carol = Uuid::parse_str("c0000003-0000-0000-0000-000000000003")?;
    let input = resolved_input(message_db_id, thread_db_id);
    let save = |from_contact_id| UpsertedContacts {
        from_contact_id: Some(from_contact_id),
        recipients: vec![bob.clone()],
    };
    repo.insert_message(&input, &save(alice), link_id, None, true)
        .await?;

    let attachment = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_attachments (id, message_id, provider_attachment_id) VALUES ($1, $2, 'attachment')",
        attachment,
        message_db_id,
    )
    .execute(&pool)
    .await?;
    let document = Uuid::now_v7().to_string();
    let mut tx = pool.begin().await?;
    // No owner behind the foreign key.
    sqlx::query!("SET LOCAL session_replication_role = 'replica'")
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner) VALUES ($1, 'attached.pdf', 'macro|nobody@example.com')"#,
        document,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("SET LOCAL session_replication_role = 'origin'")
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO document_email (document_id, email_attachment_id) VALUES ($1, $2)",
        document,
        attachment,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    assert_eq!(
        document_participants(&pool, &document).await?,
        ["alice@example.com", "bob@example.com"]
            .map(String::from)
            .into()
    );

    repo.insert_message(&input, &save(carol), link_id, None, true)
        .await?;
    assert_eq!(
        document_participants(&pool, &document).await?,
        ["alice@example.com", "bob@example.com", "carol@example.com"]
            .map(String::from)
            .into()
    );
    Ok(())
}

// ── span fields ───────────────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn draft_save_and_delete_spans_record_no_personal_data(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let telemetry = email_core::telemetry_capture::Telemetry::default();
    let _guard = telemetry.install();
    let inbox = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let owner = sqlx::query_scalar!("SELECT macro_id FROM email_links WHERE id = $1", inbox)
        .fetch_one(&pool)
        .await?;
    let actor = MacroUserIdStr::parse_from_str(&owner)?;
    let address = actor.email_str().to_owned();
    let service = super::thread_unread::service(pool);
    let input = CreateDraftInput {
        frozen_signature_html: None,
        draft_generation: 0,
        sender_email: None,
        db_id: Some(macro_uuid::generate_uuid_v7()),
        provider_id: None,
        replying_to_id: None,
        provider_thread_id: None,
        thread_db_id: Some(macro_uuid::generate_uuid_v7()),
        subject: "Quarterly plans".to_owned(),
        to: vec![ContactInfo {
            email: "alice@example.com".to_owned(),
            name: Some("Alice Example".to_owned()),
            photo_url: None,
        }],
        cc: vec![],
        bcc: vec![],
        body_text: Some("See you Tuesday".to_owned()),
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: None,
        include_signature: Some(false),
        actor: None,
        draft_client_binding: None,
        thread_client_binding: None,
    };

    let saved = service
        .save_draft_for_user_impl(actor.clone(), Some(inbox), input)
        .await?;
    service
        .delete_draft_for_user_impl(actor, saved.draft.db_id, saved.draft.draft_generation)
        .await?;

    let spans = telemetry.all_spans();
    for name in ["save_draft_for_user_impl", "delete_draft_for_user_impl"] {
        assert!(
            spans.iter().any(|(span, _)| *span == name),
            "{name} opened no span"
        );
    }
    for (span, fields) in &spans {
        for (field, value) in fields {
            for personal in [
                address.as_str(),
                "alice@example.com",
                "Alice Example",
                "Quarterly plans",
                "See you Tuesday",
            ] {
                assert!(
                    !value.contains(personal),
                    "span {span} field {field} records {personal}: {value}"
                );
            }
        }
    }
    Ok(())
}
