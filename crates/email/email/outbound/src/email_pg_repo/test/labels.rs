use super::*;
use email_core::models::{LabelListVisibility, LabelType, MessageListVisibility};

// ── list_labels_by_link_id ──────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_thread_labels"))
)]
async fn test_list_labels_by_link_id_returns_all_labels(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;

    let labels = repo.list_labels_by_link_id(link_id).await?;

    // Fixture has 4 labels for this link: INBOX, UNREAD, STARRED, MyCustomLabel
    assert_eq!(labels.len(), 4);

    // Verify ordering by name
    let names: Vec<&str> = labels.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, vec!["INBOX", "MyCustomLabel", "STARRED", "UNREAD"]);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_thread_labels"))
)]
async fn test_list_labels_by_link_id_field_mapping(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;

    let labels = repo.list_labels_by_link_id(link_id).await?;
    let inbox = labels.iter().find(|l| l.name == "INBOX").unwrap();

    assert_eq!(
        inbox.id,
        Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")?
    );
    assert_eq!(inbox.link_id, link_id);
    assert_eq!(inbox.provider_label_id, "INBOX");
    assert_eq!(inbox.message_list_visibility, MessageListVisibility::Show);
    assert_eq!(inbox.label_list_visibility, LabelListVisibility::LabelShow);
    assert_eq!(inbox.type_, LabelType::System);

    let custom = labels.iter().find(|l| l.name == "MyCustomLabel").unwrap();
    assert_eq!(custom.provider_label_id, "Label_123");
    assert_eq!(custom.type_, LabelType::User);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_thread_labels"))
)]
async fn test_list_labels_by_link_id_isolates_by_link(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let other_link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb")?;

    let labels = repo.list_labels_by_link_id(other_link_id).await?;

    // The other link has only 1 label in the fixture
    assert_eq!(labels.len(), 1);
    assert_eq!(labels[0].name, "INBOX");
    assert_eq!(labels[0].link_id, other_link_id);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_thread_labels"))
)]
async fn test_list_labels_by_link_id_nonexistent_link(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let fake_link_id = Uuid::parse_str("99999999-9999-9999-9999-999999999999")?;

    let labels = repo.list_labels_by_link_id(fake_link_id).await?;

    assert!(labels.is_empty());

    Ok(())
}

// ── labels_by_thread_ids ────────────────────────────────────────────

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_single_thread(pool: Pool<Postgres>) -> anyhow::Result<()> {
    const _: &sqlx::migrate::Migrator = &MACRO_DB_MIGRATIONS; // Dummy reference for IDE
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let thread_ids = vec![Uuid::parse_str("11111111-1111-1111-1111-111111111111")?];
    let labels = repo
        .labels_by_thread_ids(&thread_ids, Some(&inbox_owner(&repo.pool).await))
        .await?;

    assert_eq!(labels.len(), 2, "Thread 1 should have 2 labels");

    let inbox_label = labels.iter().find(|l| l.name == "INBOX");
    assert!(inbox_label.is_some(), "Should have INBOX label");

    let important_label = labels.iter().find(|l| l.name == "IMPORTANT");
    assert!(important_label.is_some(), "Should have IMPORTANT label");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_multiple_threads(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let thread_ids = vec![
        Uuid::parse_str("11111111-1111-1111-1111-111111111111")?,
        Uuid::parse_str("22222222-2222-2222-2222-222222222222")?,
    ];
    let labels = repo
        .labels_by_thread_ids(&thread_ids, Some(&inbox_owner(&repo.pool).await))
        .await?;

    // Thread 1 has 2 labels (INBOX, IMPORTANT)
    // Thread 2 has 2 labels (INBOX, SENT)
    // Should get four unique labels as it's distinct across (thread_id, label_id)
    assert_eq!(
        labels.len(),
        4,
        "Should have 4 unique labels across both threads"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_no_duplicate_labels_same_thread(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    // Thread 3 has multiple messages with the same label
    let thread_ids = vec![Uuid::parse_str("33333333-3333-3333-3333-333333333333")?];
    let labels = repo
        .labels_by_thread_ids(&thread_ids, Some(&inbox_owner(&repo.pool).await))
        .await?;

    assert_eq!(
        labels.len(),
        1,
        "Should have only 1 label despite multiple messages having it"
    );
    assert_eq!(labels[0].name, "INBOX");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_thread_with_no_labels(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let thread_ids = vec![Uuid::parse_str("44444444-4444-4444-4444-444444444444")?];
    let labels = repo
        .labels_by_thread_ids(&thread_ids, Some(&inbox_owner(&repo.pool).await))
        .await?;

    assert_eq!(
        labels.len(),
        0,
        "Thread with no messages/labels should return empty"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_empty_input(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let thread_ids: Vec<Uuid> = vec![];
    let labels = repo
        .labels_by_thread_ids(&thread_ids, Some(&inbox_owner(&repo.pool).await))
        .await?;

    assert_eq!(labels.len(), 0, "Empty input should return empty result");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_different_label_types(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let thread_ids = vec![Uuid::parse_str("55555555-5555-5555-5555-555555555555")?];
    let labels = repo
        .labels_by_thread_ids(&thread_ids, Some(&inbox_owner(&repo.pool).await))
        .await?;

    assert_eq!(labels.len(), 2, "Should have both system and user labels");

    let system_label = labels.iter().find(|l| l.name == "INBOX");
    assert!(system_label.is_some());
    assert_eq!(system_label.unwrap().type_, LabelType::System);

    let user_label = labels.iter().find(|l| l.name == "MyCustomLabel");
    assert!(user_label.is_some());
    assert_eq!(user_label.unwrap().type_, LabelType::User);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_labels", "email_labels_pending_tags")
    )
)]
async fn test_labels_by_thread_ids_overlays_pending_tags(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let first = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let second = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;

    let mut labels: Vec<(Uuid, String)> = repo
        .labels_by_thread_ids(&[first, second], Some(&inbox_owner(&repo.pool).await))
        .await?
        .into_iter()
        .map(|label| (label.thread_id, label.provider_label_id))
        .collect();
    labels.sort();

    assert_eq!(
        labels,
        vec![
            (first, "IMPORTANT".to_owned()),
            (first, "INBOX".to_owned()),
            (first, "Label_123".to_owned()),
            (second, "INBOX".to_owned()),
        ]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_labels", "email_labels_pending_tags")
    )
)]
async fn test_labels_by_message_ids_overlays_pending_tags(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let first = Uuid::parse_str("11111111-aaaa-aaaa-aaaa-111111111111")?;
    let second = Uuid::parse_str("22222222-aaaa-aaaa-aaaa-222222222222")?;

    let labels = repo
        .labels_by_message_ids(&[first, second], Some(&inbox_owner(&repo.pool).await))
        .await?;
    let provider_ids = |message_id: Uuid| -> Vec<String> {
        labels[&message_id]
            .iter()
            .map(|label| label.provider_label_id.clone())
            .collect()
    };

    assert_eq!(provider_ids(first), vec!["IMPORTANT", "INBOX", "Label_123"]);
    assert_eq!(provider_ids(second), vec!["INBOX"]);

    Ok(())
}

async fn user_label_thread_ids(
    pool: &Pool<Postgres>,
    label_name: &str,
) -> anyhow::Result<Vec<Uuid>> {
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let mut thread_ids: Vec<Uuid> = preview_views::user_label::user_label_preview_cursor(
        pool,
        &[link_id],
        50,
        &Query::Sort(SimpleSortMethod::UpdatedAt, ()),
        label_name,
    )
    .await?
    .into_iter()
    .map(|row| row.id)
    .collect();
    thread_ids.sort();
    Ok(thread_ids)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_labels", "email_labels_pending_tags")
    )
)]
async fn test_user_label_preview_includes_pending_tags(pool: Pool<Postgres>) -> anyhow::Result<()> {
    assert_eq!(
        user_label_thread_ids(&pool, "MyCustomLabel").await?,
        vec![
            Uuid::parse_str("11111111-1111-1111-1111-111111111111")?,
            Uuid::parse_str("55555555-5555-5555-5555-555555555555")?,
        ]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_labels", "email_labels_queued_deletes")
    )
)]
async fn test_labels_by_thread_ids_hides_queued_label_deletes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let first = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let second = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    let fifth = Uuid::parse_str("55555555-5555-5555-5555-555555555555")?;

    let mut labels: Vec<(Uuid, String)> = repo
        .labels_by_thread_ids(
            &[first, second, fifth],
            Some(&inbox_owner(&repo.pool).await),
        )
        .await?
        .into_iter()
        .map(|label| (label.thread_id, label.provider_label_id))
        .collect();
    labels.sort();

    assert_eq!(
        labels,
        vec![
            (first, "IMPORTANT".to_owned()),
            (first, "INBOX".to_owned()),
            (second, "INBOX".to_owned()),
            (second, "SENT".to_owned()),
            (fifth, "INBOX".to_owned()),
        ]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_labels", "email_labels_queued_deletes")
    )
)]
async fn test_labels_by_message_ids_hides_queued_label_deletes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let first = Uuid::parse_str("11111111-aaaa-aaaa-aaaa-111111111111")?;
    let second = Uuid::parse_str("22222222-aaaa-aaaa-aaaa-222222222222")?;
    let fifth = Uuid::parse_str("55555555-aaaa-aaaa-aaaa-555555555555")?;

    let labels = repo
        .labels_by_message_ids(
            &[first, second, fifth],
            Some(&inbox_owner(&repo.pool).await),
        )
        .await?;
    let provider_ids = |message_id: Uuid| -> Vec<String> {
        labels[&message_id]
            .iter()
            .map(|label| label.provider_label_id.clone())
            .collect()
    };

    assert_eq!(provider_ids(first), vec!["IMPORTANT", "INBOX"]);
    assert_eq!(provider_ids(second), vec!["INBOX", "SENT"]);
    assert_eq!(provider_ids(fifth), vec!["INBOX"]);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_labels", "email_labels_queued_deletes")
    )
)]
async fn test_user_label_preview_hides_queued_label_deletes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    assert!(
        user_label_thread_ids(&pool, "MyCustomLabel")
            .await?
            .is_empty()
    );

    Ok(())
}

fn relation_scans<'a>(
    node: &'a serde_json::Value,
    relation: &str,
    scans: &mut Vec<&'a serde_json::Value>,
) {
    if node["Relation Name"] == relation {
        scans.push(node);
    }
    for child in node["Plans"].as_array().into_iter().flatten() {
        relation_scans(child, relation, scans);
    }
}

fn scan_index_conds(node: &serde_json::Value) -> String {
    let mut conds: Vec<&str> = ["Index Cond", "Recheck Cond"]
        .iter()
        .filter_map(|key| node.get(*key).and_then(|v| v.as_str()))
        .collect();
    for child in node["Plans"].as_array().into_iter().flatten() {
        if let Some(cond) = child["Index Cond"].as_str() {
            conds.push(cond);
        }
    }
    conds.join(" ")
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_labels", "email_labels_bulk")
    )
)]
async fn test_labels_by_thread_ids_reads_labels_by_message_index(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let huge_thread = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let second_thread = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    // Grow one thread to 5,000 messages so estimated rows are large enough
    // that an unfenced join would switch to a sequential scan of
    // `email_message_labels`.
    sqlx::query(
        r#"
        INSERT INTO email_messages (id, provider_id, thread_id, link_id, internal_date_ts,
            snippet, subject, is_read, is_sent, is_draft, has_attachments, created_at, updated_at)
        SELECT gen_random_uuid(), 'huge-msg-' || n, $1, 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa',
            NOW(), '', '', true, false, false, false, NOW(), NOW()
        FROM generate_series(1, 5000) AS n
        "#,
    )
    .bind(huge_thread)
    .execute(&pool)
    .await?;
    sqlx::query(
        "ANALYZE email_messages, email_message_labels, email_labels, email_pending_mailbox_state",
    )
    .execute(&pool)
    .await?;

    let mut thread_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM email_threads WHERE id <> $1 LIMIT 450")
            .bind(huge_thread)
            .fetch_all(&pool)
            .await?;
    thread_ids.push(huge_thread);
    thread_ids.push(second_thread);
    let reader = inbox_owner(&pool).await;

    for plan_mode in ["force_custom_plan", "force_generic_plan"] {
        let mut tx = pool.begin().await?;
        sqlx::query("SET LOCAL enable_seqscan = off")
            .execute(&mut *tx)
            .await?;
        sqlx::query(&format!("SET LOCAL plan_cache_mode = {plan_mode}"))
            .execute(&mut *tx)
            .await?;
        let plan: serde_json::Value = sqlx::query_scalar(&format!(
            "EXPLAIN (FORMAT JSON) {}",
            include_str!("../preview/labels_by_thread_ids.sql")
        ))
        .bind(&thread_ids)
        .bind(reader.as_ref())
        .fetch_one(&mut *tx)
        .await?;

        let root = &plan[0]["Plan"];

        let mut msg_scans = Vec::new();
        relation_scans(root, "email_messages", &mut msg_scans);
        assert!(
            !msg_scans.is_empty(),
            "{plan_mode}: missing email_messages scan: {plan}"
        );
        for scan in msg_scans {
            let cond = scan_index_conds(scan);
            assert!(
                cond.contains("thread_id = ") && !cond.contains("ANY"),
                "{plan_mode}: email_messages must be read per thread_id, got {scan}"
            );
        }

        let mut label_edge_scans = Vec::new();
        relation_scans(root, "email_message_labels", &mut label_edge_scans);
        assert!(
            !label_edge_scans.is_empty(),
            "{plan_mode}: plan must read email_message_labels: {plan}"
        );
        for scan in label_edge_scans {
            let cond = scan_index_conds(scan);
            assert!(
                cond.contains("message_id = m.id"),
                "{plan_mode}: email_message_labels must be probed by message_id, got {scan}"
            );
        }

        let mut pending_scans = Vec::new();
        relation_scans(root, "email_pending_mailbox_state", &mut pending_scans);
        assert!(
            !pending_scans.is_empty(),
            "{plan_mode}: plan must check email_pending_mailbox_state: {plan}"
        );
        for scan in pending_scans {
            let cond = scan_index_conds(scan);
            assert!(
                cond.contains("message_id = m.id"),
                "{plan_mode}: email_pending_mailbox_state must be probed by message_id, got {scan}"
            );
        }
    }

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_filters_user_labels_across_owned_linked_and_other_inboxes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let reader = inbox_owner(&repo.pool).await;
    let owned_thread = Uuid::parse_str("55555555-5555-5555-5555-555555555555")?;
    let linked_thread = Uuid::parse_str("66666666-6666-6666-6666-666666666666")?;
    let other_thread = Uuid::parse_str("77777777-7777-7777-7777-777777777777")?;
    let partial_remove_thread = Uuid::parse_str("33333333-3333-3333-3333-333333333333")?;

    // Set up a linked inbox (accessible to reader via macro_user_links) and an
    // unrelated inbox (reader should see only System labels on its thread).
    sqlx::raw_sql(
        r#"
        INSERT INTO "macro_user" (id, username, email, stripe_customer_id)
        SELECT '10000000-0000-0000-0000-000000000001', email_address, email_address, 'cus_1'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO "macro_user" (id, username, email, stripe_customer_id)
        VALUES ('10000000-0000-0000-0000-000000000002', 'linked@example.com', 'linked@example.com', 'cus_2');
        INSERT INTO "User" (id, email, name, macro_user_id)
        SELECT macro_id, email_address, 'User 1', '10000000-0000-0000-0000-000000000001'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO "User" (id, email, name, macro_user_id)
        VALUES ('macro|linked@example.com', 'linked@example.com', 'Linked', '10000000-0000-0000-0000-000000000002');
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
        VALUES
            ('aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'macro|linked@example.com', 'linked', 'linked@example.com', 'OUTLOOK', true, NOW(), NOW()),
            ('aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'macro|other@example.com', 'other', 'other@example.com', 'GMAIL', true, NOW(), NOW());
        INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
        SELECT macro_id, 'macro|linked@example.com', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, is_read, created_at, updated_at)
        VALUES
            ('66666666-6666-6666-6666-666666666666', 'thread6', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', true, false, NOW(), NOW()),
            ('77777777-7777-7777-7777-777777777777', 'thread7', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', true, false, NOW(), NOW());
        INSERT INTO email_labels (id, link_id, provider_label_id, name, message_list_visibility, label_list_visibility, type, created_at)
        VALUES
            ('66666666-bbbb-bbbb-bbbb-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'INBOX', 'INBOX', 'Show', 'LabelShow', 'System', NOW()),
            ('66666666-cccc-cccc-cccc-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'LinkedTag', 'LinkedCustom', 'Show', 'LabelShow', 'User', NOW()),
            ('77777777-bbbb-bbbb-bbbb-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'INBOX', 'INBOX', 'Show', 'LabelShow', 'System', NOW()),
            ('77777777-cccc-cccc-cccc-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'SecretTag', 'SecretCustom', 'Show', 'LabelShow', 'User', NOW());
        INSERT INTO email_messages (id, thread_id, link_id, provider_id, created_at, updated_at)
        VALUES
            ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-6666-6666-6666-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'msg6', NOW(), NOW()),
            ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-7777-7777-7777-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'msg7', NOW(), NOW());
        INSERT INTO email_message_labels (message_id, label_id)
        VALUES
            ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-bbbb-bbbb-bbbb-666666666666'),
            ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-cccc-cccc-cccc-666666666666'),
            ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-bbbb-bbbb-bbbb-777777777777'),
            ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-cccc-cccc-cccc-777777777777');
        -- Thread 3 has two messages with INBOX: pending-removing INBOX on only
        -- one message must keep INBOX on the thread via the other message.
        INSERT INTO email_mailbox_commands (id, link_id, generation, actor_id, intent, status)
        SELECT 'cccccccc-0000-0000-0000-000000000099', id, 1, macro_id, '{}'::jsonb, 'pending'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO email_pending_mailbox_state (message_id, attribute, command_id, desired)
        VALUES
            ('33333333-aaaa-aaaa-aaaa-333333333333', 'tag:INBOX', 'cccccccc-0000-0000-0000-000000000099', 'false'::jsonb),
            ('33333333-bbbb-bbbb-bbbb-333333333333', 'is_read', 'cccccccc-0000-0000-0000-000000000099', 'false'::jsonb);
        "#,
    )
    .execute(&repo.pool)
    .await?;

    // Include duplicate thread IDs to confirm deduplication across inputs.
    let ids = [
        owned_thread,
        linked_thread,
        other_thread,
        partial_remove_thread,
        owned_thread,
    ];

    let mut visible: Vec<(Uuid, String)> = repo
        .labels_by_thread_ids(&ids, Some(&reader))
        .await?
        .into_iter()
        .map(|label| (label.thread_id, label.name))
        .collect();
    visible.sort();
    assert_eq!(
        visible,
        vec![
            (partial_remove_thread, "INBOX".to_owned()),
            (owned_thread, "INBOX".to_owned()),
            (owned_thread, "MyCustomLabel".to_owned()),
            (linked_thread, "INBOX".to_owned()),
            (linked_thread, "LinkedCustom".to_owned()),
            (other_thread, "INBOX".to_owned()),
        ],
        "reader sees System labels everywhere plus User labels for owned and linked inboxes only"
    );

    let mut system_only: Vec<(Uuid, String)> = repo
        .labels_by_thread_ids(&ids, None)
        .await?
        .into_iter()
        .map(|label| (label.thread_id, label.name))
        .collect();
    system_only.sort();
    assert_eq!(
        system_only,
        vec![
            (partial_remove_thread, "INBOX".to_owned()),
            (owned_thread, "INBOX".to_owned()),
            (linked_thread, "INBOX".to_owned()),
            (other_thread, "INBOX".to_owned()),
        ],
        "missing reader receives System labels only"
    );

    Ok(())
}

/// Pins `labels_by_thread_ids` against the view-based query over
/// `email_effective_message_labels` across pending adds, partial and full
/// pending removals, queued vs completed label deletes, and reader scopes.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_labels"))
)]
async fn test_labels_by_thread_ids_matches_effective_message_labels_view(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let reader = inbox_owner(&repo.pool).await;
    let thread1 = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let thread2 = Uuid::parse_str("22222222-2222-2222-2222-222222222222")?;
    let thread3 = Uuid::parse_str("33333333-3333-3333-3333-333333333333")?;
    let thread4 = Uuid::parse_str("44444444-4444-4444-4444-444444444444")?;
    let thread5 = Uuid::parse_str("55555555-5555-5555-5555-555555555555")?;
    let linked_thread = Uuid::parse_str("66666666-6666-6666-6666-666666666666")?;
    let other_thread = Uuid::parse_str("77777777-7777-7777-7777-777777777777")?;

    sqlx::raw_sql(
        r#"
        -- Additional User label for a surviving pending add on thread 1, plus
        -- linked and unrelated inboxes to exercise reader filtering.
        INSERT INTO "macro_user" (id, username, email, stripe_customer_id)
        SELECT '20000000-0000-0000-0000-000000000001', email_address, email_address, 'cus_v1'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO "macro_user" (id, username, email, stripe_customer_id)
        VALUES ('20000000-0000-0000-0000-000000000002', 'linked@example.com', 'linked@example.com', 'cus_v2');
        INSERT INTO "User" (id, email, name, macro_user_id)
        SELECT macro_id, email_address, 'User 1', '20000000-0000-0000-0000-000000000001'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO "User" (id, email, name, macro_user_id)
        VALUES ('macro|linked@example.com', 'linked@example.com', 'Linked', '20000000-0000-0000-0000-000000000002');
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
        VALUES
            ('aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'macro|linked@example.com', 'linked', 'linked@example.com', 'OUTLOOK', true, NOW(), NOW()),
            ('aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'macro|other@example.com', 'other', 'other@example.com', 'GMAIL', true, NOW(), NOW());
        INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
        SELECT macro_id, 'macro|linked@example.com', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO email_labels (id, link_id, provider_label_id, name, message_list_visibility, label_list_visibility, type, created_at)
        VALUES
            ('ffffffff-ffff-ffff-ffff-ffffffffffff', 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 'PendingTag', 'PendingTag', 'Show', 'LabelShow', 'User', NOW()),
            ('66666666-bbbb-bbbb-bbbb-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'INBOX', 'INBOX', 'Show', 'LabelShow', 'System', NOW()),
            ('66666666-cccc-cccc-cccc-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'LinkedTag', 'LinkedTag', 'Show', 'LabelShow', 'User', NOW()),
            ('77777777-bbbb-bbbb-bbbb-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'INBOX', 'INBOX', 'Show', 'LabelShow', 'System', NOW()),
            ('77777777-cccc-cccc-cccc-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'OtherTag', 'OtherTag', 'Show', 'LabelShow', 'User', NOW());
        INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, is_read, created_at, updated_at)
        VALUES
            ('66666666-6666-6666-6666-666666666666', 'thread6', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', true, false, NOW(), NOW()),
            ('77777777-7777-7777-7777-777777777777', 'thread7', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', true, false, NOW(), NOW());
        INSERT INTO email_messages (id, thread_id, link_id, provider_id, created_at, updated_at)
        VALUES
            ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-6666-6666-6666-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'msg6', NOW(), NOW()),
            ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-7777-7777-7777-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'msg7', NOW(), NOW());
        INSERT INTO email_message_labels (message_id, label_id)
        VALUES
            ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-bbbb-bbbb-bbbb-666666666666'),
            ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-cccc-cccc-cccc-666666666666'),
            ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-bbbb-bbbb-bbbb-777777777777'),
            ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-cccc-cccc-cccc-777777777777');

        -- Pending add (PendingTag on thread 1), full pending removal (SENT on
        -- thread 2), partial pending removal on one of two messages (INBOX on
        -- thread 3 msg3a while msg3b still carries it), and non-tag state.
        INSERT INTO email_mailbox_commands (id, link_id, generation, actor_id, intent, status)
        SELECT 'cccccccc-0000-0000-0000-000000000101', id, 1, macro_id, '{}'::jsonb, 'pending'
        FROM email_links
        WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';
        INSERT INTO email_pending_mailbox_state (message_id, attribute, command_id, desired)
        VALUES
            ('11111111-aaaa-aaaa-aaaa-111111111111', 'tag:PendingTag', 'cccccccc-0000-0000-0000-000000000101', 'true'::jsonb),
            ('22222222-aaaa-aaaa-aaaa-222222222222', 'tag:SENT', 'cccccccc-0000-0000-0000-000000000101', 'false'::jsonb),
            ('33333333-aaaa-aaaa-aaaa-333333333333', 'tag:INBOX', 'cccccccc-0000-0000-0000-000000000101', 'false'::jsonb),
            ('33333333-bbbb-bbbb-bbbb-333333333333', 'is_read', 'cccccccc-0000-0000-0000-000000000101', 'false'::jsonb);

        -- Queued label delete hides MyCustomLabel (Label_123 on thread 5);
        -- completed delete leaves IMPORTANT (thread 1) visible.
        INSERT INTO email_mailbox_settings_work (id, link_id, kind, resource_key, revision, completed_revision)
        VALUES
            ('dddddddd-0000-0000-0000-000000000101', 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 'delete_label', 'Label_123', 2, 1),
            ('dddddddd-0000-0000-0000-000000000102', 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 'delete_label', 'IMPORTANT', 1, 1);
        "#,
    )
    .execute(&repo.pool)
    .await?;

    let thread_ids = [
        thread1,
        thread2,
        thread3,
        thread4,
        thread5,
        linked_thread,
        other_thread,
    ];

    for current_reader in [Some(&reader), None] {
        let mut actual: Vec<(Uuid, Uuid)> = repo
            .labels_by_thread_ids(&thread_ids, current_reader)
            .await?
            .into_iter()
            .map(|label| (label.thread_id, label.id))
            .collect();
        actual.sort();

        let mut via_view: Vec<(Uuid, Uuid)> = sqlx::query_as(
            r#"
            SELECT labels.thread_id, labels.id
            FROM (
                SELECT DISTINCT ON (l.id, m.thread_id)
                    l.id,
                    m.thread_id,
                    l.link_id,
                    l.type
                FROM email_messages m
                JOIN email_effective_message_labels ml ON m.id = ml.message_id
                JOIN email_labels l ON ml.label_id = l.id
                WHERE m.thread_id = ANY($1)
                OFFSET 0
            ) labels
            WHERE labels.type = 'System'
                OR labels.link_id IN (
                    SELECT el.id FROM email_links el WHERE el.macro_id = $2
                    UNION ALL
                    SELECT mul.link_id FROM macro_user_links mul WHERE mul.primary_macro_id = $2
                )
            "#,
        )
        .bind(&thread_ids[..])
        .bind(current_reader.map(|value| value.as_ref()))
        .fetch_all(&repo.pool)
        .await?;
        via_view.sort();

        assert_eq!(
            actual, via_view,
            "labels_by_thread_ids must match email_effective_message_labels for reader={current_reader:?}"
        );
        // Pin key cases so neither side can match vacuously.
        let pending_tag_id = Uuid::parse_str("ffffffff-ffff-ffff-ffff-ffffffffffff")?;
        let deleted_label_id = Uuid::parse_str("eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee")?;
        let sent_label_id = Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd")?;
        let inbox_label_id = Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")?;
        assert_eq!(
            actual.contains(&(thread1, pending_tag_id)),
            current_reader.is_some(),
            "pending add must appear for owner only"
        );
        assert!(
            !actual.contains(&(thread2, sent_label_id)),
            "pending removal on thread 2's only message must hide SENT"
        );
        assert!(
            actual.contains(&(thread3, inbox_label_id)),
            "pending removal on one of two messages must keep INBOX on thread 3"
        );
        assert!(
            !actual.contains(&(thread5, deleted_label_id)),
            "queued label delete must hide Label_123 on thread 5"
        );
    }

    Ok(())
}
