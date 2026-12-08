use super::*;
use email_core::ports::EmailUserRepo;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recipient_scores_rank_by_frecency_weight_and_merge_across_inboxes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_a = Uuid::from_u128(0x101);
    let link_b = Uuid::from_u128(0x102);
    let thread_a = Uuid::from_u128(0x201);
    let thread_b = Uuid::from_u128(0x202);

    sqlx::query(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES
            ($1, 'macro|viewer@example.com', 'fa-1', 'viewer@example.com', 'GMAIL'),
            ($2, 'macro|shared@example.com', 'fa-2', 'shared@example.com', 'GMAIL')
        "#,
    )
    .bind(link_a)
    .bind(link_b)
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO email_threads (id, link_id, provider_id) VALUES
            ($1, $2, 'th-a'),
            ($3, $4, 'th-b')
        "#,
    )
    .bind(thread_a)
    .bind(link_a)
    .bind(thread_b)
    .bind(link_b)
    .execute(&pool)
    .await?;

    // Contacts on link A and link B (same email merged across both inboxes)
    let c_self = Uuid::from_u128(0x301);
    let c_frequent_a = Uuid::from_u128(0x302);
    let c_frequent_b = Uuid::from_u128(0x303);
    let c_once_to = Uuid::from_u128(0x304);
    let c_once_cc = Uuid::from_u128(0x305);
    let c_old = Uuid::from_u128(0x306);
    let c_draft_only = Uuid::from_u128(0x307);

    sqlx::query(
        r#"
        INSERT INTO email_contacts (id, link_id, email_address, name) VALUES
            ($1, $8, 'viewer@example.com', 'Viewer'),
            ($2, $8, 'frequent@example.com', 'Frequent A'),
            ($3, $9, 'Frequent@example.com', 'Frequent B'),
            ($4, $8, 'once-to@example.com', 'Once To'),
            ($5, $8, 'once-cc@example.com', 'Once Cc'),
            ($6, $8, 'old@example.com', 'Old Contact'),
            ($7, $8, 'draft-only@example.com', 'Draft Only')
        "#,
    )
    .bind(c_self)
    .bind(c_frequent_a)
    .bind(c_frequent_b)
    .bind(c_once_to)
    .bind(c_once_cc)
    .bind(c_old)
    .bind(c_draft_only)
    .bind(link_a)
    .bind(link_b)
    .execute(&pool)
    .await?;

    let now = Utc::now();
    // Frequent recipient: 4 TO messages across link A & link B over the past 5 days.
    for idx in 1..=4_i64 {
        let msg_id = Uuid::from_u128(0x400 + idx as u128);
        let (link, thread, contact) = if idx % 2 == 0 {
            (link_b, thread_b, c_frequent_b)
        } else {
            (link_a, thread_a, c_frequent_a)
        };
        let ts = now - chrono::Duration::days(idx);
        sqlx::query(
            r#"
            INSERT INTO email_messages (id, thread_id, link_id, provider_id, internal_date_ts, is_sent, is_draft)
            VALUES ($1, $2, $3, $4, $5, true, false)
            "#,
        )
        .bind(msg_id)
        .bind(thread)
        .bind(link)
        .bind(format!("freq-{idx}"))
        .bind(ts)
        .execute(&pool)
        .await?;
        sqlx::query(
            r#"
            INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
            VALUES ($1, $2, 'TO')
            "#,
        )
        .bind(msg_id)
        .bind(contact)
        .execute(&pool)
        .await?;
    }

    // One-off TO recipient emailed 1 hour ago, plus self-CC on same message
    let msg_once_to = Uuid::from_u128(0x501);
    sqlx::query(
        r#"
        INSERT INTO email_messages (id, thread_id, link_id, provider_id, internal_date_ts, is_sent, is_draft)
        VALUES ($1, $2, $3, 'once-to', $4, true, false)
        "#,
    )
    .bind(msg_once_to)
    .bind(thread_a)
    .bind(link_a)
    .bind(now - chrono::Duration::hours(1))
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"
        INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES
            ($1, $2, 'TO'),
            ($1, $3, 'CC')
        "#,
    )
    .bind(msg_once_to)
    .bind(c_once_to)
    .bind(c_self)
    .execute(&pool)
    .await?;

    // One-off CC recipient emailed at the exact same timestamp as once-to
    let msg_once_cc = Uuid::from_u128(0x502);
    sqlx::query(
        r#"
        INSERT INTO email_messages (id, thread_id, link_id, provider_id, internal_date_ts, is_sent, is_draft)
        VALUES ($1, $2, $3, 'once-cc', $4, true, false)
        "#,
    )
    .bind(msg_once_cc)
    .bind(thread_a)
    .bind(link_a)
    .bind(now - chrono::Duration::hours(1))
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"
        INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
        VALUES ($1, $2, 'CC')
        "#,
    )
    .bind(msg_once_cc)
    .bind(c_once_cc)
    .execute(&pool)
    .await?;

    // Old TO recipient emailed 120 days ago
    let msg_old = Uuid::from_u128(0x503);
    sqlx::query(
        r#"
        INSERT INTO email_messages (id, thread_id, link_id, provider_id, internal_date_ts, is_sent, is_draft)
        VALUES ($1, $2, $3, 'old', $4, true, false)
        "#,
    )
    .bind(msg_old)
    .bind(thread_a)
    .bind(link_a)
    .bind(now - chrono::Duration::days(120))
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"
        INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
        VALUES ($1, $2, 'TO')
        "#,
    )
    .bind(msg_old)
    .bind(c_old)
    .execute(&pool)
    .await?;

    // Draft and received messages must NOT contribute
    let msg_draft = Uuid::from_u128(0x504);
    sqlx::query(
        r#"
        INSERT INTO email_messages (id, thread_id, link_id, provider_id, internal_date_ts, is_sent, is_draft)
        VALUES ($1, $2, $3, 'draft', $4, true, true)
        "#,
    )
    .bind(msg_draft)
    .bind(thread_a)
    .bind(link_a)
    .bind(now)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"
        INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
        VALUES ($1, $2, 'TO')
        "#,
    )
    .bind(msg_draft)
    .bind(c_draft_only)
    .execute(&pool)
    .await?;

    let repo = EmailPgRepo::new(
        pool.clone(),
        Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let scores = repo
        .user_email_recipient_scores_for_links(
            &[link_a, link_b],
            &[
                "viewer@example.com".to_owned(),
                "shared@example.com".to_owned(),
            ],
            2_000,
            100,
        )
        .await?;

    let emails: Vec<&str> = scores.iter().map(|row| row.email.as_str()).collect();
    assert_eq!(
        emails,
        vec![
            "frequent@example.com",
            "once-to@example.com",
            "once-cc@example.com",
            "old@example.com",
        ]
    );
    // Repeated emails lift frecency_ms strictly above last_sent_ms; CC lowers it below last_sent_ms.
    assert!(scores[0].frecency_ms > scores[0].last_sent_ms);
    assert!(scores[1].frecency_ms > scores[2].frecency_ms);
    assert!(scores[2].frecency_ms < scores[2].last_sent_ms);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recipient_scores_respect_per_link_message_bound(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link = Uuid::from_u128(0x601);
    let thread = Uuid::from_u128(0x602);
    let c_recent = Uuid::from_u128(0x603);
    let c_beyond_window = Uuid::from_u128(0x604);

    sqlx::query(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
        VALUES ($1, 'macro|viewer@example.com', 'fa-1', 'viewer@example.com', 'GMAIL')
        "#,
    )
    .bind(link)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO email_threads (id, link_id, provider_id) VALUES ($1, $2, 'th-bound')")
        .bind(thread)
        .bind(link)
        .execute(&pool)
        .await?;
    sqlx::query(
        r#"
        INSERT INTO email_contacts (id, link_id, email_address, name) VALUES
            ($1, $3, 'recent@example.com', 'Recent'),
            ($2, $3, 'beyond@example.com', 'Beyond')
        "#,
    )
    .bind(c_recent)
    .bind(c_beyond_window)
    .bind(link)
    .execute(&pool)
    .await?;

    let now = Utc::now();
    for (idx, contact, days_ago) in [
        (1_u128, c_recent, 1_i64),
        (2_u128, c_recent, 2_i64),
        (3_u128, c_beyond_window, 3_i64),
    ] {
        let msg = Uuid::from_u128(0x700 + idx);
        sqlx::query(
            r#"
            INSERT INTO email_messages (id, thread_id, link_id, provider_id, internal_date_ts, is_sent, is_draft)
            VALUES ($1, $2, $3, $4, $5, true, false)
            "#,
        )
        .bind(msg)
        .bind(thread)
        .bind(link)
        .bind(format!("m-{idx}"))
        .bind(now - chrono::Duration::days(days_ago))
        .execute(&pool)
        .await?;
        sqlx::query(
            "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO')",
        )
        .bind(msg)
        .bind(contact)
        .execute(&pool)
        .await?;
    }

    let repo = EmailPgRepo::new(
        pool.clone(),
        Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let scores = repo
        .user_email_recipient_scores_for_links(&[link], &[], 2, 100)
        .await?;
    assert_eq!(scores.len(), 1);
    assert_eq!(scores[0].email, "recent@example.com");
    Ok(())
}
