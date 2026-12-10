use crate::contacts::get::{
    ContactDisplayNameRow, fetch_address_book_emails_by_link_id,
    fetch_contact_names_by_link_ids_and_emails, fetch_contacts_by_link_id,
    fetch_contacts_emails_by_link_id, fetch_db_recipients_in_bulk, fetch_senders_by_message_ids,
    fetch_top_sent_contact_emails_by_link_id, link_has_any_message_with,
};
use anyhow::Result;
use email_types::db::address::EmailRecipientType;
use email_types::email::service::address::ContactInfoWithInteraction;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::types::Uuid;
use sqlx::{Pool, Postgres};
use std::collections::HashMap;

/// Mirrors the `/email/contacts` handler: union the caller's owned inboxes and
/// group each inbox's contacts by link id. A two-inbox user must see both
/// inboxes' contacts under their own link ids.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_two_links"))
)]
async fn fetch_contacts_unions_across_links_for_one_user(pool: Pool<Postgres>) -> Result<()> {
    let links = crate::links::get::fetch_links_by_fusionauth_user_id(&pool, "fa-multi").await?;
    assert_eq!(links.len(), 2, "user owns two inboxes");

    let mut contacts: HashMap<Uuid, Vec<ContactInfoWithInteraction>> = HashMap::new();
    for link in &links {
        contacts.insert(link.id, fetch_contacts_by_link_id(&pool, link.id).await?);
    }

    let link1 = Uuid::parse_str("d1000000-0000-0000-0000-000000000001")?;
    let link2 = Uuid::parse_str("d2000000-0000-0000-0000-000000000002")?;

    assert_eq!(contacts[&link1].len(), 1);
    assert_eq!(contacts[&link1][0].extra.email_address, "alice@example.com");
    assert_eq!(contacts[&link2].len(), 1);
    assert_eq!(contacts[&link2][0].extra.email_address, "bob@example.com");

    Ok(())
}

// ============================================================================
// Tests for fetch_senders_by_message_ids
// ============================================================================

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_senders_by_message_ids_returns_senders_grouped_by_message_id(
    pool: Pool<Postgres>,
) -> Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS;

    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-000000006501")?;
    let message_id_2 = Uuid::parse_str("00000000-0000-0000-0000-000000006502")?;

    let result = fetch_senders_by_message_ids(&pool, &[message_id_1, message_id_2]).await?;

    assert_eq!(result.len(), 2);
    assert!(result.contains_key(&message_id_1));
    assert!(result.contains_key(&message_id_2));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_senders_by_message_ids_returns_correct_contact_data(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-000000006501")?;

    let result = fetch_senders_by_message_ids(&pool, &[message_id_1]).await?;

    let sender = result.get(&message_id_1).unwrap();
    assert_eq!(
        sender.id,
        Uuid::parse_str("00000000-0000-0000-0000-0000000c6001")?
    );
    assert_eq!(sender.email_address, Some("alice@example.com".to_string()));
    // from_name overrides contact name
    assert_eq!(sender.name, Some("Alice Custom Name".to_string()));
    assert_eq!(
        sender.original_photo_url,
        Some("https://photos.example.com/alice.jpg".to_string())
    );
    assert_eq!(
        sender.sfs_photo_url,
        Some("https://sfs.example.com/alice.jpg".to_string())
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_senders_by_message_ids_uses_contact_name_when_no_from_name(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_id_2 = Uuid::parse_str("00000000-0000-0000-0000-000000006502")?;

    let result = fetch_senders_by_message_ids(&pool, &[message_id_2]).await?;

    let sender = result.get(&message_id_2).unwrap();
    // No from_name on message, so contact name is used
    assert_eq!(sender.name, Some("Bob Sender".to_string()));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_senders_by_message_ids_excludes_messages_without_from_contact(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_with_sender = Uuid::parse_str("00000000-0000-0000-0000-000000006501")?;
    let message_without_sender = Uuid::parse_str("00000000-0000-0000-0000-000000006503")?;

    let result =
        fetch_senders_by_message_ids(&pool, &[message_with_sender, message_without_sender]).await?;

    assert_eq!(result.len(), 1);
    assert!(result.contains_key(&message_with_sender));
    assert!(!result.contains_key(&message_without_sender));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_senders_by_message_ids_returns_empty_for_empty_input(
    pool: Pool<Postgres>,
) -> Result<()> {
    let result = fetch_senders_by_message_ids(&pool, &[]).await?;

    assert!(result.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_senders_by_message_ids_returns_empty_for_nonexistent_messages(
    pool: Pool<Postgres>,
) -> Result<()> {
    let nonexistent_message_id = Uuid::parse_str("00000000-0000-0000-0000-00000000ffff")?;

    let result = fetch_senders_by_message_ids(&pool, &[nonexistent_message_id]).await?;

    assert!(result.is_empty());

    Ok(())
}

// ============================================================================
// Tests for fetch_db_recipients_in_bulk
// ============================================================================

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_db_recipients_in_bulk_returns_recipients_grouped_by_message_id(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-000000006501")?;
    let message_id_2 = Uuid::parse_str("00000000-0000-0000-0000-000000006502")?;

    let result = fetch_db_recipients_in_bulk(&pool, &[message_id_1, message_id_2]).await?;

    assert_eq!(result.len(), 2);

    // Message 1 should have 2 recipients (TO and CC)
    let msg_1_recipients = result.get(&message_id_1).unwrap();
    assert_eq!(msg_1_recipients.len(), 2);

    // Message 2 should have 3 recipients (TO, CC, BCC)
    let msg_2_recipients = result.get(&message_id_2).unwrap();
    assert_eq!(msg_2_recipients.len(), 3);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_db_recipients_in_bulk_returns_correct_contact_data(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_id_1 = Uuid::parse_str("00000000-0000-0000-0000-000000006501")?;

    let result = fetch_db_recipients_in_bulk(&pool, &[message_id_1]).await?;

    let msg_1_recipients = result.get(&message_id_1).unwrap();

    // Find TO recipient (Charlie)
    let to_recipient = msg_1_recipients
        .iter()
        .find(|(_, rt)| *rt == EmailRecipientType::To)
        .unwrap();

    assert_eq!(
        to_recipient.0.id,
        Uuid::parse_str("00000000-0000-0000-0000-0000000c6003")?
    );
    assert_eq!(
        to_recipient.0.email_address,
        Some("charlie@example.com".to_string())
    );
    assert_eq!(to_recipient.0.name, Some("Charlie Recipient".to_string()));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_db_recipients_in_bulk_excludes_messages_without_recipients(
    pool: Pool<Postgres>,
) -> Result<()> {
    let message_with_recipients = Uuid::parse_str("00000000-0000-0000-0000-000000006501")?;
    let message_without_recipients = Uuid::parse_str("00000000-0000-0000-0000-000000006504")?;

    let result = fetch_db_recipients_in_bulk(
        &pool,
        &[message_with_recipients, message_without_recipients],
    )
    .await?;

    assert_eq!(result.len(), 1);
    assert!(result.contains_key(&message_with_recipients));
    assert!(!result.contains_key(&message_without_recipients));

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_db_recipients_in_bulk_returns_empty_for_empty_input(
    pool: Pool<Postgres>,
) -> Result<()> {
    let result = fetch_db_recipients_in_bulk(&pool, &[]).await?;

    assert!(result.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn fetch_db_recipients_in_bulk_returns_empty_for_nonexistent_messages(
    pool: Pool<Postgres>,
) -> Result<()> {
    let nonexistent_message_id = Uuid::parse_str("00000000-0000-0000-0000-00000000ffff")?;

    let result = fetch_db_recipients_in_bulk(&pool, &[nonexistent_message_id]).await?;

    assert!(result.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("address_book_and_top_contacts"))
)]
async fn fetch_address_book_emails_returns_every_non_automated_contact(
    pool: Pool<Postgres>,
) -> Result<()> {
    let link_id = Uuid::parse_str("ab000000-0000-0000-0000-000000000001")?;

    let emails = fetch_address_book_emails_by_link_id(&pool, link_id).await?;

    // Includes contacts the user never emailed, lowercased, without noreply@.
    assert_eq!(
        emails,
        vec![
            "alice@acme.com",
            "bob@acme.com",
            "carol@gmail.com",
            "dave@example.org"
        ]
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("address_book_and_top_contacts"))
)]
async fn fetch_top_sent_contact_emails_ranks_by_messages_sent(pool: Pool<Postgres>) -> Result<()> {
    let link_id = Uuid::parse_str("ab000000-0000-0000-0000-000000000001")?;

    let top = fetch_top_sent_contact_emails_by_link_id(&pool, link_id, 10).await?;
    // carol: 3 messages, alice: 1. The automated address and the contact only
    // addressed in a draft are excluded or ranked by actual sends.
    assert_eq!(top, vec!["carol@gmail.com", "alice@acme.com"]);

    let capped = fetch_top_sent_contact_emails_by_link_id(&pool, link_id, 1).await?;
    assert_eq!(capped, vec!["carol@gmail.com"]);
    Ok(())
}

/// The CRM cleanup keeps a correspondent while the mailbox has mail with
/// them. Mail the provider no longer has (an Outlook message deleted there,
/// kept as a `provider_missing` row) no longer counts, in either direction.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn link_has_any_message_with_skips_mail_deleted_at_the_provider(
    pool: Pool<Postgres>,
) -> Result<()> {
    let link = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, 'macro|owner@example.com', 'owner', 'owner@example.com', 'OUTLOOK')"#,
        link
    )
    .execute(&pool)
    .await?;
    let thread = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread,
        link
    )
    .execute(&pool)
    .await?;
    let mut contacts = HashMap::new();
    for email in ["carol@acme.example", "dave@acme.example"] {
        let id = sqlx::query_scalar!(
            "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3) RETURNING id",
            Uuid::now_v7(),
            link,
            email
        )
        .fetch_one(&pool)
        .await?;
        contacts.insert(email, id);
    }
    // Received from Carol; sent to Dave.
    let received = Uuid::now_v7();
    let sent = Uuid::now_v7();
    for (id, from, is_sent) in [
        (received, Some(contacts["carol@acme.example"]), false),
        (sent, None, true),
    ] {
        sqlx::query!(
            r#"INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, is_sent, is_draft)
               VALUES ($1, $2, $3, $4, $5, false)"#,
            id,
            thread,
            link,
            from,
            is_sent
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO')",
        sent,
        contacts["dave@acme.example"]
    )
    .execute(&pool)
    .await?;
    for email in ["Carol@acme.example", "dave@acme.example"] {
        assert!(
            link_has_any_message_with(&pool, link, email).await?,
            "the mailbox has mail with {email}"
        );
    }

    sqlx::query!(
        r#"UPDATE email_messages SET mailbox_state = '{"provider_missing":true}'::jsonb
           WHERE id = ANY($1)"#,
        &[received, sent][..]
    )
    .execute(&pool)
    .await?;
    for email in ["Carol@acme.example", "dave@acme.example"] {
        assert!(
            !link_has_any_message_with(&pool, link, email).await?,
            "mail with {email} deleted at the provider still counts"
        );
    }
    Ok(())
}
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn fetch_contacts_emails_by_link_id_preserves_plus_subaddresses(
    pool: Pool<Postgres>,
) -> Result<()> {
    let link = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, 'macro|owner@example.com', 'owner', 'owner@example.com', 'GMAIL')"#,
        link
    )
    .execute(&pool)
    .await?;
    let thread = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread,
        link
    )
    .execute(&pool)
    .await?;
    let sent = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, is_sent, is_draft)
           VALUES ($1, $2, $3, true, false)"#,
        sent,
        thread,
        link
    )
    .execute(&pool)
    .await?;
    for (email, recipient_type) in [
        ("bob@acme.example", "TO"),
        ("Bob+Ops@acme.example", "CC"),
        ("noreply@acme.example", "BCC"),
    ] {
        let contact_id = sqlx::query_scalar!(
            "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3) RETURNING id",
            Uuid::now_v7(),
            link,
            email
        )
        .fetch_one(&pool)
        .await?;
        sqlx::query!(
            "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, $3::text::email_recipient_type)",
            sent,
            contact_id,
            recipient_type
        )
        .execute(&pool)
        .await?;
    }

    let mut emails = fetch_contacts_emails_by_link_id(&pool, link).await?;
    emails.sort();
    assert_eq!(emails, vec!["bob+ops@acme.example", "bob@acme.example"]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn fetch_contact_names_by_link_ids_and_emails_scopes_to_requested_links_case_insensitively(
    pool: Pool<Postgres>,
) -> Result<()> {
    let own_link = Uuid::now_v7();
    let other_link = Uuid::now_v7();
    for (link_id, macro_id, fa_id, email) in [
        (
            own_link,
            "macro|owner@example.com",
            "fa-owner",
            "owner@example.com",
        ),
        (
            other_link,
            "macro|stranger@example.com",
            "fa-stranger",
            "stranger@example.com",
        ),
    ] {
        sqlx::query!(
            r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
               VALUES ($1, $2, $3, $4, 'GMAIL')"#,
            link_id,
            macro_id,
            fa_id,
            email,
        )
        .execute(&pool)
        .await?;
    }

    for (link_id, email_address, name) in [
        (own_link, "Receipts@Example.com", Some("Acme Billing")),
        (own_link, "noreply@example.com", None),
        (other_link, "receipts@example.com", Some("Other Inbox Name")),
        (other_link, "secret@example.com", Some("Stranger Only")),
    ] {
        sqlx::query!(
            r#"INSERT INTO email_contacts (id, link_id, email_address, name)
               VALUES ($1, $2, $3, $4)"#,
            Uuid::now_v7(),
            link_id,
            email_address,
            name,
        )
        .execute(&pool)
        .await?;
    }

    let rows = fetch_contact_names_by_link_ids_and_emails(
        &pool,
        &[own_link],
        &[
            "receipts@example.com".to_string(),
            "noreply@example.com".to_string(),
            "secret@example.com".to_string(),
        ],
    )
    .await?;

    assert_eq!(
        rows,
        vec![ContactDisplayNameRow {
            link_id: own_link,
            email: "receipts@example.com".to_string(),
            name: "Acme Billing".to_string(),
        }]
    );
    Ok(())
}

/// The end-of-backfill contact set: recipients of sent mail, as written and
/// lowercased, leaving out mail that is in spam or trash now.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("fetch_contacts_in_bulk"))
)]
async fn sent_contact_emails_keep_plus_tags_and_skip_spam_and_trash(
    pool: Pool<Postgres>,
) -> Result<()> {
    let link = Uuid::parse_str("00000000-0000-0000-0000-000000000601")?;
    let tagged = Uuid::parse_str("00000000-0000-0000-0000-0000000c6006")?;
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, 'Charlie+News@example.com')",
        tagged,
        link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ('00000000-0000-0000-0000-000000006501', $1, 'TO')",
        tagged
    )
    .execute(&pool)
    .await?;
    // Message 1 (to Charlie, Diana and the tagged address) is sent; message 2
    // (to Eve, Charlie and Diana) is sent but in spam.
    sqlx::query!(
        "UPDATE email_messages SET is_sent = TRUE WHERE link_id = $1",
        link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_labels (id, link_id, provider_label_id, name, message_list_visibility, label_list_visibility, type, created_at)
         VALUES ('00000000-0000-0000-0000-00000001f001', $1, 'SPAM', 'SPAM', 'Show', 'LabelShow', 'System', NOW())",
        link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_labels (message_id, label_id) VALUES ('00000000-0000-0000-0000-000000006502', '00000000-0000-0000-0000-00000001f001')"
    )
    .execute(&pool)
    .await?;

    assert_eq!(
        fetch_contacts_emails_by_link_id(&pool, link).await?,
        [
            "charlie+news@example.com",
            "charlie@example.com",
            "diana@example.com"
        ]
    );

    // Outlook and IMAP record trash and junk in the message's mailbox state,
    // and have no system labels.
    sqlx::query!(
        "UPDATE email_links SET provider = 'OUTLOOK' WHERE id = $1",
        link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"UPDATE email_messages SET mailbox_state = '{"in_trash":true}'::jsonb
           WHERE id = '00000000-0000-0000-0000-000000006501'"#
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        fetch_contacts_emails_by_link_id(&pool, link).await?,
        [
            "charlie@example.com",
            "diana@example.com",
            "eve@example.com"
        ]
    );
    sqlx::query!(
        r#"UPDATE email_messages SET mailbox_state = '{"in_junk":true}'::jsonb
           WHERE id = '00000000-0000-0000-0000-000000006502'"#
    )
    .execute(&pool)
    .await?;
    assert!(
        fetch_contacts_emails_by_link_id(&pool, link)
            .await?
            .is_empty()
    );
    Ok(())
}
