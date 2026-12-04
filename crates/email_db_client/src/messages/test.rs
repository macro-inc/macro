use crate::messages::get::{draft_exists_with_id, filter_existing_provider_message_ids};
use crate::messages::scheduled::get::get_scheduled_db_messages_by_link_id;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::types::Uuid;
use sqlx::{Pool, Postgres};

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("draft_exists_with_id"))
)]
async fn draft_exists_with_id_returns_true_for_existing_draft(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000e01")?;
    let draft_id = Uuid::parse_str("00000000-0000-0000-0000-00000000e501")?;

    let exists = draft_exists_with_id(&pool, link_id, draft_id).await?;

    assert!(exists);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("draft_exists_with_id"))
)]
async fn draft_exists_with_id_returns_false_for_non_draft_message(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000e01")?;
    let non_draft_id = Uuid::parse_str("00000000-0000-0000-0000-00000000e502")?;

    let exists = draft_exists_with_id(&pool, link_id, non_draft_id).await?;

    assert!(!exists);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("draft_exists_with_id"))
)]
async fn draft_exists_with_id_returns_false_for_wrong_link_id(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let wrong_link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000e02")?;
    let draft_id = Uuid::parse_str("00000000-0000-0000-0000-00000000e501")?;

    let exists = draft_exists_with_id(&pool, wrong_link_id, draft_id).await?;

    assert!(!exists);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("draft_exists_with_id"))
)]
async fn draft_exists_with_id_returns_false_for_nonexistent_message(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000e01")?;
    let nonexistent_id = Uuid::parse_str("00000000-0000-0000-0000-00000000efff")?;

    let exists = draft_exists_with_id(&pool, link_id, nonexistent_id).await?;

    assert!(!exists);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_returns_unsent_only(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;
    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 100).await?;

    // Should return 3 unsent scheduled messages
    assert_eq!(result.len(), 3);

    // Verify all returned messages are unsent scheduled messages
    let returned_ids: Vec<Uuid> = result.iter().map(|m| m.id).collect();

    let unsent_1 = Uuid::parse_str("00000000-0000-0000-0000-0000000d0001")?;
    let unsent_2 = Uuid::parse_str("00000000-0000-0000-0000-0000000d0002")?;
    let unsent_3 = Uuid::parse_str("00000000-0000-0000-0000-0000000d0003")?;

    assert!(
        returned_ids.contains(&unsent_1),
        "Should include unsent message 1"
    );
    assert!(
        returned_ids.contains(&unsent_2),
        "Should include unsent message 2"
    );
    assert!(
        returned_ids.contains(&unsent_3),
        "Should include unsent message 3"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_excludes_sent_messages(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;
    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 100).await?;

    let returned_ids: Vec<Uuid> = result.iter().map(|m| m.id).collect();

    // Already sent scheduled message should NOT be included
    let sent_msg = Uuid::parse_str("00000000-0000-0000-0000-0000000d0004")?;
    assert!(
        !returned_ids.contains(&sent_msg),
        "Should not include already sent message"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_excludes_non_scheduled_messages(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;
    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 100).await?;

    let returned_ids: Vec<Uuid> = result.iter().map(|m| m.id).collect();

    // Regular non-scheduled message should NOT be included
    let regular_msg = Uuid::parse_str("00000000-0000-0000-0000-0000000d0005")?;
    assert!(
        !returned_ids.contains(&regular_msg),
        "Should not include non-scheduled message"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_excludes_immediate_send_undo_rows(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;
    let immediate_send_id = Uuid::parse_str("00000000-0000-0000-0000-0000000d0001")?;
    sqlx::query!(
        "UPDATE email_messages SET is_draft = false WHERE id = $1",
        immediate_send_id
    )
    .execute(&pool)
    .await?;

    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 100).await?;

    assert!(
        result.iter().all(|message| message.id != immediate_send_id),
        "Immediate-send undo rows are not user-created scheduled drafts"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_isolates_by_link_id(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;
    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 100).await?;

    let returned_ids: Vec<Uuid> = result.iter().map(|m| m.id).collect();

    // Message from other link should NOT be included
    let other_link_msg = Uuid::parse_str("00000000-0000-0000-0000-0000000d0006")?;
    assert!(
        !returned_ids.contains(&other_link_msg),
        "Should not include messages from other links"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_orders_by_created_at_desc(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;
    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 100).await?;

    // Should be ordered by created_at DESC (newest first)
    assert_eq!(
        result[0].subject,
        Some("Newest scheduled message".to_string())
    );
    assert_eq!(
        result[1].subject,
        Some("Middle scheduled message".to_string())
    );
    assert_eq!(
        result[2].subject,
        Some("Oldest scheduled message".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_respects_limit(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;

    // Request only 2 messages
    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 2).await?;

    assert_eq!(result.len(), 2);

    // Should return the 2 newest (ordered by created_at DESC)
    assert_eq!(
        result[0].subject,
        Some("Newest scheduled message".to_string())
    );
    assert_eq!(
        result[1].subject,
        Some("Middle scheduled message".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_respects_offset(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;

    // Skip first 2 messages
    let result = get_scheduled_db_messages_by_link_id(&pool, link_id, 2, 100).await?;

    assert_eq!(result.len(), 1);

    // Should return only the oldest message
    assert_eq!(
        result[0].subject,
        Some("Oldest scheduled message".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_pagination_works(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001")?;

    // Page 1: limit 1, offset 0
    let page1 = get_scheduled_db_messages_by_link_id(&pool, link_id, 0, 1).await?;
    assert_eq!(page1.len(), 1);
    assert_eq!(
        page1[0].subject,
        Some("Newest scheduled message".to_string())
    );

    // Page 2: limit 1, offset 1
    let page2 = get_scheduled_db_messages_by_link_id(&pool, link_id, 1, 1).await?;
    assert_eq!(page2.len(), 1);
    assert_eq!(
        page2[0].subject,
        Some("Middle scheduled message".to_string())
    );

    // Page 3: limit 1, offset 2
    let page3 = get_scheduled_db_messages_by_link_id(&pool, link_id, 2, 1).await?;
    assert_eq!(page3.len(), 1);
    assert_eq!(
        page3[0].subject,
        Some("Oldest scheduled message".to_string())
    );

    // Page 4: limit 1, offset 3 (no more results)
    let page4 = get_scheduled_db_messages_by_link_id(&pool, link_id, 3, 1).await?;
    assert!(page4.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_scheduled_db_messages"))
)]
async fn get_scheduled_db_messages_returns_empty_for_nonexistent_link(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let nonexistent_link_id = Uuid::parse_str("00000000-0000-0000-0000-999999999999")?;
    let result = get_scheduled_db_messages_by_link_id(&pool, nonexistent_link_id, 0, 100).await?;

    assert!(result.is_empty());

    Ok(())
}

const READ_STATUS_LINK: &str = "00000000-0000-0000-0000-000000000e11";
const READ_STATUS_OTHER_LINK: &str = "00000000-0000-0000-0000-000000000e12";
const READ_STATUS_MSG_A: &str = "00000000-0000-0000-0000-00000000e611";
const READ_STATUS_MSG_B: &str = "00000000-0000-0000-0000-00000000e612";
const READ_STATUS_OTHER_MSG: &str = "00000000-0000-0000-0000-00000000e613";

async fn fetch_is_read(pool: &Pool<Postgres>, message_id: Uuid) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar!(
        "SELECT is_read FROM email_messages WHERE id = $1",
        message_id
    )
    .fetch_one(pool)
    .await?)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("message_read_status"))
)]
async fn update_message_read_status_batch_marks_messages_read(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str(READ_STATUS_LINK)?;
    let message_ids = vec![
        Uuid::parse_str(READ_STATUS_MSG_A)?,
        Uuid::parse_str(READ_STATUS_MSG_B)?,
    ];

    let updated = crate::messages::update::update_message_read_status_batch(
        &pool,
        message_ids.clone(),
        link_id,
        true,
    )
    .await?;

    assert_eq!(updated, 2);
    for id in message_ids {
        assert!(fetch_is_read(&pool, id).await?);
    }

    Ok(())
}

/// The inbox that owns a thread is not always owned by the macro user acting on it:
/// shared and delegated inboxes are owned by a separate fusion user. Scoping this
/// update by anything other than the link silently matched zero rows, leaving
/// `is_read` diverged from the labels and the denormalized thread flag.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("message_read_status"))
)]
async fn update_message_read_status_batch_scopes_to_owning_link(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let other_link_id = Uuid::parse_str(READ_STATUS_OTHER_LINK)?;
    let message_id = Uuid::parse_str(READ_STATUS_MSG_A)?;

    // Ids that belong to a different link than the one supplied must not be updated,
    // and the returned count exposes the mismatch to the domain.
    let result = crate::messages::update::update_message_read_status_batch(
        &pool,
        vec![message_id],
        other_link_id,
        true,
    )
    .await;

    assert_eq!(result?, 0);
    assert!(!fetch_is_read(&pool, message_id).await?);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("message_read_status"))
)]
async fn update_message_read_status_batch_leaves_other_inboxes_untouched(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str(READ_STATUS_LINK)?;
    let other_message_id = Uuid::parse_str(READ_STATUS_OTHER_MSG)?;

    let updated = crate::messages::update::update_message_read_status_batch(
        &pool,
        vec![Uuid::parse_str(READ_STATUS_MSG_A)?],
        link_id,
        true,
    )
    .await?;

    assert_eq!(updated, 1);
    assert!(!fetch_is_read(&pool, other_message_id).await?);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("message_read_status"))
)]
async fn update_message_read_status_ignores_wrong_link(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let other_link_id = Uuid::parse_str(READ_STATUS_OTHER_LINK)?;
    let message_id = Uuid::parse_str(READ_STATUS_MSG_A)?;

    let mut conn = pool.acquire().await?;
    let updated = crate::messages::update::update_message_read_status(
        &mut conn,
        message_id,
        other_link_id,
        true,
    )
    .await?;

    assert!(updated.is_none());
    assert!(!fetch_is_read(&pool, message_id).await?);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("draft_exists_with_id"))
)]
async fn filter_existing_provider_message_ids_partitions_known_and_missing(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000e01")?;
    let other_link_id = Uuid::parse_str("00000000-0000-0000-0000-000000000e02")?;

    let requested = vec![
        "provider-msg-e501".to_string(),
        "provider-msg-e502".to_string(),
        "provider-msg-missing".to_string(),
    ];

    let existing = filter_existing_provider_message_ids(&pool, link_id, &requested).await?;
    assert!(existing.contains("provider-msg-e501"));
    assert!(existing.contains("provider-msg-e502"));
    assert!(!existing.contains("provider-msg-missing"));
    assert_eq!(existing.len(), 2);

    // Messages belong to the first link only.
    let cross_link = filter_existing_provider_message_ids(&pool, other_link_id, &requested).await?;
    assert!(cross_link.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("draft_exists_with_id"))
)]
async fn parsed_reads_preserve_restored_draft_generation(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use crate::messages::get_parsed::{
        get_paginated_parsed_messages_by_thread_id, get_parsed_message_by_id,
        get_parsed_messages_by_id_batch,
    };
    let draft_id = Uuid::parse_str("00000000-0000-0000-0000-00000000e501")?;
    sqlx::query!(
        "UPDATE email_messages SET draft_generation = 2 WHERE id = $1",
        draft_id
    )
    .execute(&pool)
    .await?;
    let single = get_parsed_message_by_id(&pool, &draft_id).await?.unwrap();
    assert_eq!(single.draft_generation, 2);
    assert_eq!(serde_json::to_value(&single)?["draft_generation"], 2);
    let batch = get_parsed_messages_by_id_batch(&pool, &[draft_id]).await?;
    assert_eq!(batch[0].draft_generation, 2);
    let page =
        get_paginated_parsed_messages_by_thread_id(&pool, single.thread_db_id, 0, 100).await?;
    assert_eq!(
        page.iter()
            .find(|message| message.db_id == draft_id)
            .unwrap()
            .draft_generation,
        2
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_thread_summary_info"))
)]
async fn parsed_thread_pages_omit_messages_missing_at_the_provider(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use crate::messages::get_parsed::get_paginated_parsed_messages_by_thread_id;
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001c")?;
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000301")?;
    let shown: std::collections::HashSet<Uuid> =
        get_paginated_parsed_messages_by_thread_id(&pool, thread_id, 0, 100)
            .await?
            .into_iter()
            .map(|message| message.db_id)
            .collect();
    assert!(!shown.is_empty());

    // Outlook no longer has these: a received message deleted there and a
    // draft discarded there. Both stay as tombstones.
    for (id, is_draft) in [
        ("00000000-0000-0000-0000-0000000e0627", false),
        ("00000000-0000-0000-0000-0000000e0628", true),
    ] {
        sqlx::query!(
            r#"
            INSERT INTO email_messages (id, thread_id, link_id, is_draft, is_sent, mailbox_state)
            VALUES ($1, $2, $3, $4, false, '{"in_inbox":true,"provider_missing":true}'::jsonb)
            "#,
            Uuid::parse_str(id)?,
            thread_id,
            link_id,
            is_draft
        )
        .execute(&pool)
        .await?;
    }

    let after: std::collections::HashSet<Uuid> =
        get_paginated_parsed_messages_by_thread_id(&pool, thread_id, 0, 100)
            .await?
            .into_iter()
            .map(|message| message.db_id)
            .collect();
    assert_eq!(
        after, shown,
        "a message missing at the provider, draft or not, is left out of its thread"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_thread_summary_info"))
)]
async fn get_message_sender_and_pretty_sender_skips_messages_without_sender_contact(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001c")?;
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000301")?;
    let with_contact_id = Uuid::parse_str("00000000-0000-0000-0000-0000000e0601")?;
    let without_contact_id = Uuid::parse_str("00000000-0000-0000-0000-0000000e0626")?;

    sqlx::query!(
        r#"
        INSERT INTO email_messages (id, thread_id, link_id, is_draft, is_sent, from_contact_id)
        VALUES ($1, $2, $3, false, false, NULL)
        "#,
        without_contact_id,
        thread_id,
        link_id
    )
    .execute(&pool)
    .await?;

    let senders = crate::messages::get::get_message_sender_and_pretty_sender(
        &pool,
        &[link_id],
        &[with_contact_id, without_contact_id],
    )
    .await?;

    assert_eq!(senders.len(), 1);
    assert!(!senders.contains_key(&without_contact_id));
    let sender = senders.get(&with_contact_id).unwrap();
    assert_eq!(sender.sender, "alice@example.com");
    assert_eq!(sender.pretty_sender, "Alice Smith");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_thread_summary_info"))
)]
async fn parsed_search_messages_are_excluded_by_their_mailbox_facts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use crate::messages::get_parsed_search::{
        get_parsed_search_message_by_id, get_parsed_search_messages_by_thread_ids,
        get_parsed_search_messages_page_by_thread_id,
    };
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001c")?;
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000000301")?;
    let trash_label = Uuid::parse_str("00000000-0000-0000-0000-0000000a0001")?;
    let gmail_trash = Uuid::parse_str("00000000-0000-0000-0000-0000000e0630")?;
    let outlook_trash = Uuid::parse_str("00000000-0000-0000-0000-0000000e0631")?;
    let outlook_junk_pending = Uuid::parse_str("00000000-0000-0000-0000-0000000e0632")?;
    let outlook_missing = Uuid::parse_str("00000000-0000-0000-0000-0000000e0633")?;
    let outlook_restore_pending = Uuid::parse_str("00000000-0000-0000-0000-0000000e0634")?;
    let command_id = Uuid::parse_str("00000000-0000-0000-0000-0000000c0001")?;

    // A Gmail message in Trash by its label; Outlook messages by their folder
    // state, confirmed or still pending an organization command.
    for (id, state) in [
        (gmail_trash, None),
        (outlook_trash, Some(r#"{"in_inbox":false,"in_trash":true}"#)),
        (
            outlook_junk_pending,
            Some(r#"{"in_inbox":true,"in_junk":false}"#),
        ),
        (
            outlook_missing,
            Some(r#"{"in_inbox":true,"provider_missing":true}"#),
        ),
        (
            outlook_restore_pending,
            Some(r#"{"in_inbox":false,"in_trash":true}"#),
        ),
    ] {
        sqlx::query!(
            r#"
            INSERT INTO email_messages (id, thread_id, link_id, is_draft, is_sent, mailbox_state)
            VALUES ($1, $2, $3, false, false, $4::text::jsonb)
            "#,
            id,
            thread_id,
            link_id,
            state
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!(
        "INSERT INTO email_message_labels (message_id, label_id) VALUES ($1, $2)",
        gmail_trash,
        trash_label
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_mailbox_commands (id, link_id, generation, actor_id, intent, status)
        VALUES ($1, $2, 0, 'macro|owner@example.com', '{"kind":"junk","value":true}', 'pending')
        "#,
        command_id,
        link_id
    )
    .execute(&pool)
    .await?;
    for (id, attribute, desired) in [
        (outlook_junk_pending, "in_junk", "true"),
        (outlook_restore_pending, "in_trash", "false"),
    ] {
        sqlx::query!(
            r#"
            INSERT INTO email_pending_mailbox_state (message_id, attribute, command_id, desired)
            VALUES ($1, $2, $3, $4::text::jsonb)
            "#,
            id,
            attribute,
            command_id,
            desired
        )
        .execute(&pool)
        .await?;
    }

    let expected = std::collections::HashSet::from([
        gmail_trash,
        outlook_trash,
        outlook_junk_pending,
        outlook_missing,
    ]);
    let excluded = |messages: Vec<models_email::service::message::ParsedSearchMessage>| {
        messages
            .into_iter()
            .filter(|message| message.excluded_from_search)
            .map(|message| message.db_id)
            .collect::<std::collections::HashSet<_>>()
    };
    assert_eq!(
        excluded(
            get_parsed_search_messages_page_by_thread_id(&pool, thread_id, None, 100)
                .await?
                .messages
        ),
        expected,
        "a page of a thread"
    );
    assert_eq!(
        excluded(get_parsed_search_messages_by_thread_ids(&pool, &[thread_id]).await?),
        expected,
        "a batch of threads"
    );
    for id in [
        gmail_trash,
        outlook_trash,
        outlook_junk_pending,
        outlook_missing,
    ] {
        let message = get_parsed_search_message_by_id(&pool, &id)
            .await?
            .expect("the message exists");
        assert!(message.excluded_from_search, "{id} read by id");
    }
    let restored = get_parsed_search_message_by_id(&pool, &outlook_restore_pending)
        .await?
        .expect("the message exists");
    assert!(
        !restored.excluded_from_search,
        "a pending move out of Trash counts before Outlook confirms it"
    );

    let deleted = Uuid::parse_str("00000000-0000-0000-0000-0000000e0635")?;
    assert_eq!(
        crate::messages::get_parsed_search::fetch_excluded_from_search(
            &pool,
            &[outlook_restore_pending, deleted]
        )
        .await?,
        std::collections::HashSet::from([deleted]),
        "a message deleted after the loader read it is left out"
    );
    Ok(())
}

/// A thread of `size` messages in the fixture's inbox, dated a minute apart,
/// or all undated and stored at one instant when `undated`.
async fn thread_of(
    pool: &Pool<Postgres>,
    thread_id: Uuid,
    size: i32,
    undated: bool,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("00000000-0000-0000-0000-00000000001c")?;
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread_id,
        link_id
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_messages (id, thread_id, link_id, internal_date_ts, created_at, is_draft, is_sent)
        SELECT md5($1::uuid::text || '-' || n)::uuid, $1::uuid, $2::uuid,
               CASE WHEN $4::bool THEN NULL ELSE timestamptz '2026-11-20' - n * interval '1 minute' END,
               timestamptz '2026-11-20', false, false
        FROM generate_series(1, $3::int) AS n
        "#,
        thread_id,
        link_id,
        size,
        undated
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Every message id of a thread, read a page at a time.
async fn read_in_pages(
    pool: &Pool<Postgres>,
    thread_id: Uuid,
    limit: i64,
) -> anyhow::Result<Vec<Uuid>> {
    use crate::messages::get_parsed_search::get_parsed_search_messages_page_by_thread_id;
    let mut ids = Vec::new();
    let mut after = None;
    loop {
        let page =
            get_parsed_search_messages_page_by_thread_id(pool, thread_id, after, limit).await?;
        if page.messages.is_empty() {
            return Ok(ids);
        }
        ids.extend(page.messages.iter().map(|message| message.db_id));
        after = page.last;
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_thread_summary_info"))
)]
async fn a_thread_page_after_a_delete_starts_after_the_last_message_read(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use crate::messages::get_parsed_search::get_parsed_search_messages_page_by_thread_id;
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000006632")?;
    thread_of(&pool, thread_id, 101, false).await?;

    let first = get_parsed_search_messages_page_by_thread_id(&pool, thread_id, None, 100).await?;
    assert_eq!(first.messages.len(), 100);
    // A message the first page read is deleted before the next page.
    sqlx::query!(
        "DELETE FROM email_messages WHERE id = $1",
        first.messages[0].db_id
    )
    .execute(&pool)
    .await?;
    let second =
        get_parsed_search_messages_page_by_thread_id(&pool, thread_id, first.last, 100).await?;

    let oldest = sqlx::query_scalar!(
        "SELECT id FROM email_messages WHERE thread_id = $1 ORDER BY internal_date_ts ASC LIMIT 1",
        thread_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        second
            .messages
            .iter()
            .map(|message| message.db_id)
            .collect::<Vec<_>>(),
        vec![oldest],
        "the second page holds the thread's oldest message"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("get_thread_summary_info"))
)]
async fn thread_pages_read_each_message_once_when_their_dates_are_equal(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let thread_id = Uuid::parse_str("00000000-0000-0000-0000-000000006633")?;
    thread_of(&pool, thread_id, 250, true).await?;

    let ids = read_in_pages(&pool, thread_id, 100).await?;

    let distinct: std::collections::HashSet<Uuid> = ids.iter().copied().collect();
    assert_eq!(ids.len(), 250, "a message was read twice or not at all");
    assert_eq!(distinct.len(), 250);
    Ok(())
}
