use super::*;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Witnesses {
    pub(super) first_at: Option<DateTime<Utc>>,
    pub(super) last_at: Option<DateTime<Utc>>,
    pub(super) is_sent: Option<bool>,
    pub(super) first_message_id: Option<Uuid>,
    pub(super) first_thread_id: Option<Uuid>,
    pub(super) first_contact_id: Option<Uuid>,
    pub(super) last_message_id: Option<Uuid>,
    pub(super) last_thread_id: Option<Uuid>,
    pub(super) last_contact_id: Option<Uuid>,
    pub(super) last_is_sent: Option<bool>,
}

pub(super) async fn scan_witnesses(
    pool: &PgPool,
    team: Uuid,
    link: Uuid,
    email: &str,
) -> anyhow::Result<Witnesses> {
    let set_based = sqlx::query_file!(
        "src/companies_repo/email_privacy/interactions.sql",
        team,
        link,
        email
    )
    .fetch_one(pool)
    .await?;
    let reference = sqlx::query_file!(
        "src/companies_repo/test/email_privacy/reference_interactions.sql",
        team,
        link,
        email
    )
    .fetch_one(pool)
    .await?;
    assert_eq!(
        (set_based.first_at, set_based.last_at, set_based.is_sent),
        (reference.first_at, reference.last_at, reference.is_sent),
        "set-based scan diverged from crm_email_thread_allowed for {email}"
    );
    Ok(Witnesses {
        first_at: set_based.first_at,
        last_at: set_based.last_at,
        is_sent: set_based.is_sent,
        first_message_id: set_based.first_message_id,
        first_thread_id: set_based.first_thread_id,
        first_contact_id: set_based.first_contact_id,
        last_message_id: set_based.last_message_id,
        last_thread_id: set_based.last_thread_id,
        last_contact_id: set_based.last_contact_id,
        last_is_sent: set_based.last_is_sent,
    })
}

pub(super) fn fixed_uuid(n: u128) -> Uuid {
    Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 | n)
}

pub(super) async fn insert_contact_with_id(
    pool: &PgPool,
    id: Uuid,
    link: Uuid,
    email: &str,
) -> anyhow::Result<Uuid> {
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)",
        id,
        link,
        email
    )
    .execute(pool)
    .await?;
    Ok(id)
}

pub(super) enum MsgTime {
    Internal(DateTime<Utc>),
    CreatedOnly(DateTime<Utc>),
}

pub(super) async fn insert_message_row(
    pool: &PgPool,
    message_id: Uuid,
    thread_id: Uuid,
    link: Uuid,
    from_contact: Option<Uuid>,
    time: MsgTime,
    is_sent: bool,
) -> anyhow::Result<()> {
    let (internal_date_ts, created_at) = match time {
        MsgTime::Internal(ts) => (Some(ts), ts),
        MsgTime::CreatedOnly(ts) => (None, ts),
    };
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2) ON CONFLICT (id) DO NOTHING",
        thread_id,
        link
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_messages
           (id, thread_id, link_id, from_contact_id, internal_date_ts, created_at, is_sent, is_draft)
           VALUES ($1, $2, $3, $4, $5, $6, $7, FALSE)"#,
        message_id,
        thread_id,
        link,
        from_contact,
        internal_date_ts,
        created_at,
        is_sent
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn add_recipient_id(
    pool: &PgPool,
    message_id: Uuid,
    contact_id: Uuid,
) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO')",
        message_id,
        contact_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn seed_bulk_messages(
    pool: &PgPool,
    link: Uuid,
    recipient_contact: Option<Uuid>,
    count: usize,
    start_ts: DateTime<Utc>,
    step_seconds: i64,
    is_sent: bool,
) -> anyhow::Result<()> {
    let thread_ids: Vec<Uuid> = (0..count).map(|_| Uuid::now_v7()).collect();
    let message_ids: Vec<Uuid> = (0..count).map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        r#"WITH seq AS (
               SELECT u.thread_id,
                      u.message_id,
                      $4::timestamptz + make_interval(secs => u.g * $5) AS ts
               FROM unnest($2::uuid[], $3::uuid[]) WITH ORDINALITY AS u(thread_id, message_id, g)
           ), ins_threads AS (
               INSERT INTO email_threads (id, link_id)
               SELECT thread_id, $1 FROM seq
           ), ins_messages AS (
               INSERT INTO email_messages
                   (id, thread_id, link_id, internal_date_ts, created_at, is_sent, is_draft)
               SELECT message_id, thread_id, $1, ts, ts, $6, FALSE FROM seq
           )
           INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
           SELECT message_id, $7::uuid, 'TO'
           FROM seq
           WHERE $7::uuid IS NOT NULL"#,
        link,
        &thread_ids,
        &message_ids,
        start_ts,
        step_seconds as f64,
        is_sent,
        recipient_contact
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn seed_bulk_blocked_sent_messages(
    pool: &PgPool,
    link: Uuid,
    target_contact: Uuid,
    blocker_contact: Uuid,
    count: usize,
    start_ts: DateTime<Utc>,
) -> anyhow::Result<()> {
    let thread_ids: Vec<Uuid> = (0..count).map(|_| Uuid::now_v7()).collect();
    let message_ids: Vec<Uuid> = (0..count).map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        r#"WITH seq AS (
               SELECT u.thread_id,
                      u.message_id,
                      $4::timestamptz + make_interval(secs => u.g) AS ts
               FROM unnest($2::uuid[], $3::uuid[]) WITH ORDINALITY AS u(thread_id, message_id, g)
           ), ins_threads AS (
               INSERT INTO email_threads (id, link_id)
               SELECT thread_id, $1 FROM seq
           ), ins_messages AS (
               INSERT INTO email_messages
                   (id, thread_id, link_id, internal_date_ts, created_at, is_sent, is_draft)
               SELECT message_id, thread_id, $1, ts, ts, TRUE, FALSE FROM seq
           ), ins_target AS (
               INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
               SELECT message_id, $5, 'TO' FROM seq
           )
           INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
           SELECT message_id, $6, 'CC' FROM seq"#,
        link,
        &thread_ids,
        &message_ids,
        start_ts,
        target_contact,
        blocker_contact
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn archive_only_sync_off_and_self_blocked_gate_match_thread_allowed(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;

    // Target with two threads: one clean, one with a participant on an archived
    // sync-off company's subdomain. Neither crm_blocked_domains nor
    // crm_personal_email_blocklist has any rows, so only the legacy company
    // email_sync = false bit is set.
    insert_interaction(&pool, link, "peer@clean.example", at(1), true).await?;
    let archived_thread =
        insert_interaction(&pool, link, "peer@clean.example", at(2), true).await?;
    add_participant(
        &pool,
        link,
        archived_thread,
        "cc@sub.Archived.Example",
        "CC",
        false,
    )
    .await?;
    insert_interaction(&pool, link, "self@sub.archived.example", at(3), true).await?;

    let company = insert_company(&pool, team, false, &["Archived.Example"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        company
    )
    .execute(&pool)
    .await?;

    assert_eq!(
        scan(&pool, team, link, "peer@clean.example").await?,
        (Some(at(1)), Some(at(1)), Some(true)),
        "archive-only sync-off company must keep the block gate active"
    );
    assert_eq!(
        scan(&pool, team, link, "self@sub.archived.example").await?,
        (None, None, None),
        "target on a subdomain of an archive-only sync-off company self-blocks"
    );

    // Self-block via team blocklist and personal blocklist (parent domain).
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'clean.example')",
        team
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        scan(&pool, team, link, "peer@clean.example").await?,
        (None, None, None)
    );
    sqlx::query!(
        "DELETE FROM crm_blocked_domains WHERE team_id = $1 AND domain = 'clean.example'",
        team
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain) VALUES ($1, $2, 'clean.example')",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        scan(&pool, team, link, "peer@clean.example").await?,
        (None, None, None)
    );
    sqlx::query!(
        "DELETE FROM crm_personal_email_blocklist WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        scan(&pool, team, link, "peer@clean.example").await?,
        (Some(at(1)), Some(at(1)), Some(true))
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn exact_timestamp_ties_and_null_internal_date_preserve_witnesses(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;

    // Mixed-case duplicate contacts for the same email with deterministic UUIDs.
    let contact_low =
        insert_contact_with_id(&pool, fixed_uuid(1), link, "Tie@acme.example").await?;
    let contact_high =
        insert_contact_with_id(&pool, fixed_uuid(2), link, "tie@acme.example").await?;

    // Earliest non-null tie at at(3): two threads/messages sharing exact timestamp;
    // lower message_id has BOTH contacts so contact_low must win.
    let first_msg_low = fixed_uuid(10);
    let first_thread_low = fixed_uuid(11);
    let first_msg_high = fixed_uuid(12);
    let first_thread_high = fixed_uuid(13);
    insert_message_row(
        &pool,
        first_msg_low,
        first_thread_low,
        link,
        None,
        MsgTime::Internal(at(3)),
        true,
    )
    .await?;
    add_recipient_id(&pool, first_msg_low, contact_high).await?;
    add_recipient_id(&pool, first_msg_low, contact_low).await?;
    insert_message_row(
        &pool,
        first_msg_high,
        first_thread_high,
        link,
        None,
        MsgTime::Internal(at(3)),
        true,
    )
    .await?;
    add_recipient_id(&pool, first_msg_high, contact_low).await?;

    // Latest non-null tie at at(8): lower message_id wins among equal timestamps.
    let last_msg_low = fixed_uuid(20);
    let last_thread_low = fixed_uuid(21);
    let last_msg_high = fixed_uuid(22);
    let last_thread_high = fixed_uuid(23);
    insert_message_row(
        &pool,
        last_msg_low,
        last_thread_low,
        link,
        None,
        MsgTime::Internal(at(8)),
        true,
    )
    .await?;
    add_recipient_id(&pool, last_msg_low, contact_high).await?;
    insert_message_row(
        &pool,
        last_msg_high,
        last_thread_high,
        link,
        None,
        MsgTime::Internal(at(8)),
        true,
    )
    .await?;
    add_recipient_id(&pool, last_msg_high, contact_low).await?;

    // Check ordinary (non-heavy) path first.
    let w = scan_witnesses(&pool, team, link, "tie@acme.example").await?;
    assert_eq!(w.first_at, Some(at(3)));
    assert_eq!(w.first_message_id, Some(first_msg_low));
    assert_eq!(w.first_thread_id, Some(first_thread_low));
    assert_eq!(w.first_contact_id, Some(contact_low));
    assert_eq!(w.last_at, Some(at(8)));
    assert_eq!(w.last_message_id, Some(last_msg_low));
    assert_eq!(w.last_thread_id, Some(last_thread_low));
    assert_eq!(w.last_contact_id, Some(contact_high));
    assert_eq!(w.is_sent, Some(true));
    assert_eq!(w.last_is_sent, Some(true));

    // Push the contact over the 200-recipient threshold with middle-range sent
    // messages so the index-only INTERSECT path executes and must resolve the
    // same ties (including mixed-case target_contacts).
    seed_bulk_messages(&pool, link, Some(contact_high), 250, at(5), 1, true).await?;
    let w_heavy = scan_witnesses(&pool, team, link, "tie@acme.example").await?;
    assert_eq!(
        w_heavy, w,
        "large-contact path must match small-contact witness tie-breaking"
    );

    // Received message tying exact timestamp of last_sent (at(8)) with an even
    // lower message_id must win last_message (last_is_sent = false).
    let recv_tie_msg = fixed_uuid(19);
    let recv_tie_thread = fixed_uuid(29);
    insert_message_row(
        &pool,
        recv_tie_msg,
        recv_tie_thread,
        link,
        Some(contact_low),
        MsgTime::Internal(at(8)),
        false,
    )
    .await?;
    let w_recv_tie = scan_witnesses(&pool, team, link, "tie@acme.example").await?;
    assert_eq!(w_recv_tie.last_at, Some(at(8)));
    assert_eq!(w_recv_tie.last_message_id, Some(recv_tie_msg));
    assert_eq!(w_recv_tie.last_is_sent, Some(false));
    assert_eq!(w_recv_tie.first_message_id, Some(first_msg_low));
    assert_eq!(w_recv_tie.is_sent, Some(true));
    // Remove that tie message before testing NULL-ts fallbacks below.
    sqlx::query!("DELETE FROM email_messages WHERE id = $1", recv_tie_msg)
        .execute(&pool)
        .await?;

    // NULL internal_date_ts sent messages whose created_at beats both ends.
    let null_early_msg = fixed_uuid(30);
    let null_early_thread = fixed_uuid(31);
    let null_late_msg = fixed_uuid(32);
    let null_late_thread = fixed_uuid(33);
    insert_message_row(
        &pool,
        null_early_msg,
        null_early_thread,
        link,
        None,
        MsgTime::CreatedOnly(at(1)),
        true,
    )
    .await?;
    add_recipient_id(&pool, null_early_msg, contact_low).await?;
    insert_message_row(
        &pool,
        null_late_msg,
        null_late_thread,
        link,
        None,
        MsgTime::CreatedOnly(at(10)),
        true,
    )
    .await?;
    add_recipient_id(&pool, null_late_msg, contact_high).await?;

    let w_null = scan_witnesses(&pool, team, link, "tie@acme.example").await?;
    assert_eq!(w_null.first_at, Some(at(1)));
    assert_eq!(w_null.first_message_id, Some(null_early_msg));
    assert_eq!(w_null.last_at, Some(at(10)));
    assert_eq!(w_null.last_message_id, Some(null_late_msg));

    // Blocking the NULL-ts threads falls back to the non-null tied winners.
    add_participant(
        &pool,
        link,
        null_early_thread,
        "x@blocked.example",
        "CC",
        false,
    )
    .await?;
    add_participant(
        &pool,
        link,
        null_late_thread,
        "x@blocked.example",
        "CC",
        false,
    )
    .await?;
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'blocked.example')",
        team
    )
    .execute(&pool)
    .await?;
    let w_after_block = scan_witnesses(&pool, team, link, "tie@acme.example").await?;
    assert_eq!(w_after_block, w);

    // Contact with ONLY NULL internal_date_ts sent messages.
    let only_null_contact =
        insert_contact_with_id(&pool, fixed_uuid(40), link, "onlynull@acme.example").await?;
    let only_null_msg = fixed_uuid(41);
    let only_null_thread = fixed_uuid(42);
    insert_message_row(
        &pool,
        only_null_msg,
        only_null_thread,
        link,
        None,
        MsgTime::CreatedOnly(at(4)),
        true,
    )
    .await?;
    add_recipient_id(&pool, only_null_msg, only_null_contact).await?;
    let w_only = scan_witnesses(&pool, team, link, "onlynull@acme.example").await?;
    assert_eq!(w_only.first_at, Some(at(4)));
    assert_eq!(w_only.last_at, Some(at(4)));
    assert_eq!(w_only.first_message_id, Some(only_null_msg));
    assert_eq!(w_only.last_message_id, Some(only_null_msg));

    // Received-only mixed-case contacts with exact timestamp ties at both ends.
    let rc_low =
        insert_contact_with_id(&pool, fixed_uuid(50), link, "RecvTie@acme.example").await?;
    let rc_high =
        insert_contact_with_id(&pool, fixed_uuid(51), link, "recvtie@acme.example").await?;
    let r_first_low = fixed_uuid(52);
    let r_first_high = fixed_uuid(53);
    let r_last_low = fixed_uuid(54);
    let r_last_high = fixed_uuid(55);
    insert_message_row(
        &pool,
        r_first_high,
        fixed_uuid(56),
        link,
        Some(rc_low),
        MsgTime::Internal(at(2)),
        false,
    )
    .await?;
    insert_message_row(
        &pool,
        r_first_low,
        fixed_uuid(57),
        link,
        Some(rc_high),
        MsgTime::Internal(at(2)),
        false,
    )
    .await?;
    insert_message_row(
        &pool,
        r_last_high,
        fixed_uuid(58),
        link,
        Some(rc_low),
        MsgTime::Internal(at(9)),
        false,
    )
    .await?;
    insert_message_row(
        &pool,
        r_last_low,
        fixed_uuid(59),
        link,
        Some(rc_high),
        MsgTime::Internal(at(9)),
        false,
    )
    .await?;
    let w_rtie = scan_witnesses(&pool, team, link, "recvtie@acme.example").await?;
    assert_eq!(w_rtie.first_at, Some(at(2)));
    assert_eq!(w_rtie.first_message_id, Some(r_first_low));
    assert_eq!(w_rtie.first_contact_id, Some(rc_high));
    assert_eq!(w_rtie.last_at, Some(at(9)));
    assert_eq!(w_rtie.last_message_id, Some(r_last_low));
    assert_eq!(w_rtie.last_contact_id, Some(rc_high));
    assert_eq!(w_rtie.is_sent, Some(false));
    assert_eq!(w_rtie.last_is_sent, Some(false));
    Ok(())
}
