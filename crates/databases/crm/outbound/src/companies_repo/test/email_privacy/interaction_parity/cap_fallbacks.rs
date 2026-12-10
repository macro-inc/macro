use super::witness_cases::*;
use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn large_contact_intersect_cap_fallbacks_and_received_only_match_reference(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'blocked.example')",
        team
    )
    .execute(&pool)
    .await?;

    // (a) Large contact (> 200 recipient rows) lazy probe hit: earliest sent
    // thread is blocked, 2nd earliest is eligible, and a received message is
    // newer than the latest sent message.
    let hit_contact =
        insert_contact_with_id(&pool, fixed_uuid(100), link, "hit@heavy.example").await?;
    let blocked_head_msg = fixed_uuid(101);
    let blocked_head_thread = fixed_uuid(102);
    insert_message_row(
        &pool,
        blocked_head_msg,
        blocked_head_thread,
        link,
        None,
        MsgTime::Internal(at(1)),
        true,
    )
    .await?;
    add_recipient_id(&pool, blocked_head_msg, hit_contact).await?;
    add_participant(
        &pool,
        link,
        blocked_head_thread,
        "x@blocked.example",
        "CC",
        false,
    )
    .await?;

    let eligible_head_msg = fixed_uuid(103);
    let eligible_head_thread = fixed_uuid(104);
    insert_message_row(
        &pool,
        eligible_head_msg,
        eligible_head_thread,
        link,
        None,
        MsgTime::Internal(at(2)),
        true,
    )
    .await?;
    add_recipient_id(&pool, eligible_head_msg, hit_contact).await?;

    seed_bulk_messages(&pool, link, Some(hit_contact), 250, at(3), 1, true).await?;

    let newest_recv_msg = fixed_uuid(105);
    let newest_recv_thread = fixed_uuid(106);
    insert_message_row(
        &pool,
        newest_recv_msg,
        newest_recv_thread,
        link,
        Some(hit_contact),
        MsgTime::Internal(at(11)),
        false,
    )
    .await?;

    let w_hit = scan_witnesses(&pool, team, link, "hit@heavy.example").await?;
    assert_eq!(w_hit.first_at, Some(at(2)));
    assert_eq!(w_hit.first_message_id, Some(eligible_head_msg));
    assert_eq!(w_hit.is_sent, Some(true));
    assert_eq!(w_hit.last_at, Some(at(11)));
    assert_eq!(w_hit.last_message_id, Some(newest_recv_msg));
    assert_eq!(w_hit.last_is_sent, Some(false));

    // (b) Busy-mailbox contact living entirely in the middle of unrelated sent
    // mail at both chronological ends.
    let miss_owner = "macro|miss-owner@example.com";
    insert_member(&pool, team, miss_owner).await?;
    let miss_link = insert_email_link(&pool, miss_owner, "miss-owner@example.com").await?;
    consent_to_mailbox(&pool, team, miss_link).await?;
    let miss_contact =
        insert_contact_with_id(&pool, fixed_uuid(200), miss_link, "miss@heavy.example").await?;
    seed_bulk_messages(&pool, miss_link, None, 400, at(1), 1, true).await?;
    seed_bulk_messages(&pool, miss_link, None, 400, at(12), 1, true).await?;
    let miss_first_msg = fixed_uuid(201);
    let miss_first_thread = fixed_uuid(202);
    let miss_last_msg = fixed_uuid(203);
    let miss_last_thread = fixed_uuid(204);
    insert_message_row(
        &pool,
        miss_first_msg,
        miss_first_thread,
        miss_link,
        None,
        MsgTime::Internal(at(5)),
        true,
    )
    .await?;
    add_recipient_id(&pool, miss_first_msg, miss_contact).await?;
    seed_bulk_messages(&pool, miss_link, Some(miss_contact), 250, at(6), 1, true).await?;
    insert_message_row(
        &pool,
        miss_last_msg,
        miss_last_thread,
        miss_link,
        None,
        MsgTime::Internal(at(7)),
        true,
    )
    .await?;
    add_recipient_id(&pool, miss_last_msg, miss_contact).await?;

    let w_miss = scan_witnesses(&pool, team, miss_link, "miss@heavy.example").await?;
    assert_eq!(w_miss.first_at, Some(at(5)));
    assert_eq!(w_miss.first_message_id, Some(miss_first_msg));
    assert_eq!(w_miss.last_at, Some(at(7)));
    assert_eq!(w_miss.last_message_id, Some(miss_last_msg));

    // (c) 32-candidate lazy probe caps exhausted at BOTH ends: earliest 35 and
    // latest 35 sent messages are all blocked -> stage 0 falls back to stage 10
    // and stage 1 falls back to stage 11 (deduplicated by thread_id).
    let cap_owner = "macro|cap-owner@example.com";
    insert_member(&pool, team, cap_owner).await?;
    let cap_link = insert_email_link(&pool, cap_owner, "cap-owner@example.com").await?;
    consent_to_mailbox(&pool, team, cap_link).await?;
    let cap_contact =
        insert_contact_with_id(&pool, fixed_uuid(300), cap_link, "cap@heavy.example").await?;
    let blocker =
        insert_contact_with_id(&pool, fixed_uuid(301), cap_link, "x@blocked.example").await?;
    seed_bulk_blocked_sent_messages(&pool, cap_link, cap_contact, blocker, 35, at(1)).await?;
    let cap_first_eligible_msg = fixed_uuid(302);
    let cap_first_eligible_thread = fixed_uuid(303);
    insert_message_row(
        &pool,
        cap_first_eligible_msg,
        cap_first_eligible_thread,
        cap_link,
        None,
        MsgTime::Internal(at(4)),
        true,
    )
    .await?;
    add_recipient_id(&pool, cap_first_eligible_msg, cap_contact).await?;
    seed_bulk_messages(&pool, cap_link, Some(cap_contact), 250, at(5), 1, true).await?;
    let cap_last_eligible_msg = fixed_uuid(304);
    let cap_last_eligible_thread = fixed_uuid(305);
    insert_message_row(
        &pool,
        cap_last_eligible_msg,
        cap_last_eligible_thread,
        cap_link,
        None,
        MsgTime::Internal(at(7)),
        true,
    )
    .await?;
    add_recipient_id(&pool, cap_last_eligible_msg, cap_contact).await?;
    seed_bulk_blocked_sent_messages(&pool, cap_link, cap_contact, blocker, 35, at(10)).await?;

    let w_cap = scan_witnesses(&pool, team, cap_link, "cap@heavy.example").await?;
    assert_eq!(w_cap.first_at, Some(at(4)));
    assert_eq!(w_cap.first_message_id, Some(cap_first_eligible_msg));
    assert_eq!(w_cap.last_at, Some(at(7)));
    assert_eq!(w_cap.last_message_id, Some(cap_last_eligible_msg));
    assert_eq!(w_cap.is_sent, Some(true));
    assert_eq!(w_cap.last_is_sent, Some(true));

    // (d) Large received-only contact (> 200 recipient rows on non-sent mail,
    // 0 sent messages, 2 eligible received messages).
    let recv_contact =
        insert_contact_with_id(&pool, fixed_uuid(400), cap_link, "recv@heavy.example").await?;
    seed_bulk_messages(&pool, cap_link, Some(recv_contact), 250, at(2), 1, false).await?;
    let recv_first_msg = fixed_uuid(401);
    let recv_first_thread = fixed_uuid(402);
    let recv_last_msg = fixed_uuid(403);
    let recv_last_thread = fixed_uuid(404);
    insert_message_row(
        &pool,
        recv_first_msg,
        recv_first_thread,
        cap_link,
        Some(recv_contact),
        MsgTime::Internal(at(1)),
        false,
    )
    .await?;
    insert_message_row(
        &pool,
        recv_last_msg,
        recv_last_thread,
        cap_link,
        Some(recv_contact),
        MsgTime::Internal(at(9)),
        false,
    )
    .await?;

    let w_recv = scan_witnesses(&pool, team, cap_link, "recv@heavy.example").await?;
    assert_eq!(w_recv.first_at, Some(at(1)));
    assert_eq!(w_recv.first_message_id, Some(recv_first_msg));
    assert_eq!(w_recv.last_at, Some(at(9)));
    assert_eq!(w_recv.last_message_id, Some(recv_last_msg));
    assert_eq!(w_recv.is_sent, Some(false));
    assert_eq!(w_recv.last_is_sent, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn selected_mode_empty_rules_and_heavy_paths_match_reference(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    sqlx::query!(
        "INSERT INTO crm_email_rule_revisions (team_id, user_id, revision, link_id, schema_version, definition) VALUES ($1, $2, 1, $3, 1, '{}'::jsonb)",
        team,
        OWNER,
        link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET selected_enabled = TRUE, mode = 'selected', active_rule_revision = 1 WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;

    let heavy_contact =
        insert_contact_with_id(&pool, fixed_uuid(500), link, "sel@heavy.example").await?;
    let picked_msg = fixed_uuid(501);
    let picked_thread = fixed_uuid(502);
    insert_message_row(
        &pool,
        picked_msg,
        picked_thread,
        link,
        None,
        MsgTime::Internal(at(1)),
        true,
    )
    .await?;
    add_recipient_id(&pool, picked_msg, heavy_contact).await?;
    seed_bulk_messages(&pool, link, Some(heavy_contact), 250, at(3), 1, true).await?;

    // Zero active rules short-circuits cleanly.
    assert_eq!(
        scan(&pool, team, link, "sel@heavy.example").await?,
        (None, None, None)
    );

    // Unmatched rule triggers heavy fallback and returns None.
    sqlx::query!(
        "INSERT INTO crm_email_rule_domains (team_id, user_id, revision, domain) VALUES ($1, $2, 1, 'unmatched.example')",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        scan(&pool, team, link, "sel@heavy.example").await?,
        (None, None, None)
    );

    // Adding a matching thread rule admits that exact thread.
    sqlx::query!(
        "INSERT INTO crm_email_rule_threads (team_id, user_id, revision, thread_id) VALUES ($1, $2, 1, $3)",
        team,
        OWNER,
        picked_thread
    )
    .execute(&pool)
    .await?;
    let w = scan_witnesses(&pool, team, link, "sel@heavy.example").await?;
    assert_eq!(w.first_at, Some(at(1)));
    assert_eq!(w.last_at, Some(at(1)));
    assert_eq!(w.first_message_id, Some(picked_msg));
    assert_eq!(w.last_message_id, Some(picked_msg));

    // A thread exclusion overrides the thread inclusion rule.
    sqlx::query!(
        "INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id) VALUES ($1, $2, $3, $4)",
        team,
        OWNER,
        link,
        picked_thread
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        scan(&pool, team, link, "sel@heavy.example").await?,
        (None, None, None)
    );
    Ok(())
}

pub(super) async fn seed_blocked_received_thread(
    pool: &PgPool,
    link: Uuid,
    from_contact: Uuid,
    blocker_contact: Uuid,
    count: usize,
    start_ts: DateTime<Utc>,
) -> anyhow::Result<()> {
    let thread_id = Uuid::now_v7();
    let message_ids: Vec<Uuid> = (0..count).map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread_id,
        link
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"WITH seq AS (
               SELECT u.message_id,
                      $3::timestamptz + make_interval(secs => u.g) AS ts
               FROM unnest($2::uuid[]) WITH ORDINALITY AS u(message_id, g)
           ), ins_messages AS (
               INSERT INTO email_messages
                   (id, thread_id, link_id, from_contact_id, internal_date_ts, created_at, is_sent, is_draft)
               SELECT message_id, $4, $1, $5, ts, ts, FALSE, FALSE FROM seq
           )
           INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
           SELECT message_id, $6, 'CC' FROM seq"#,
        link,
        &message_ids,
        start_ts,
        thread_id,
        from_contact,
        blocker_contact
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn received_cap_long_thread_fallbacks_match_reference(pool: PgPool) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'blocked.example')",
        team
    )
    .execute(&pool)
    .await?;
    let blocker = insert_contact_with_id(&pool, fixed_uuid(600), link, "x@blocked.example").await?;

    // (a) Received-only: 40-msg blocked thread before first eligible (Stage 12)
    // and 40-msg blocked thread after last eligible (Stage 14).
    let both_ends = insert_contact_with_id(&pool, fixed_uuid(601), link, "r1@cap.example").await?;
    seed_blocked_received_thread(&pool, link, both_ends, blocker, 40, at(1)).await?;
    let first_msg = fixed_uuid(602);
    let last_msg = fixed_uuid(603);
    insert_message_row(
        &pool,
        first_msg,
        fixed_uuid(604),
        link,
        Some(both_ends),
        MsgTime::Internal(at(4)),
        false,
    )
    .await?;
    insert_message_row(
        &pool,
        last_msg,
        fixed_uuid(605),
        link,
        Some(both_ends),
        MsgTime::Internal(at(7)),
        false,
    )
    .await?;
    seed_blocked_received_thread(&pool, link, both_ends, blocker, 40, at(10)).await?;
    let w = scan_witnesses(&pool, team, link, "r1@cap.example").await?;
    assert_eq!(
        (w.first_at, w.first_message_id, w.is_sent),
        (Some(at(4)), Some(first_msg), Some(false))
    );
    assert_eq!(
        (w.last_at, w.last_message_id, w.last_is_sent),
        (Some(at(7)), Some(last_msg), Some(false))
    );

    // (b) Sent + newer eligible received + 40-msg blocked thread at tail (Stage 14).
    let with_sent = insert_contact_with_id(&pool, fixed_uuid(610), link, "r2@cap.example").await?;
    let sent_msg = fixed_uuid(611);
    let recv_mid = fixed_uuid(612);
    insert_message_row(
        &pool,
        sent_msg,
        fixed_uuid(613),
        link,
        None,
        MsgTime::Internal(at(3)),
        true,
    )
    .await?;
    add_recipient_id(&pool, sent_msg, with_sent).await?;
    insert_message_row(
        &pool,
        recv_mid,
        fixed_uuid(614),
        link,
        Some(with_sent),
        MsgTime::Internal(at(6)),
        false,
    )
    .await?;
    seed_blocked_received_thread(&pool, link, with_sent, blocker, 40, at(10)).await?;
    let w2 = scan_witnesses(&pool, team, link, "r2@cap.example").await?;
    assert_eq!(
        (
            w2.first_message_id,
            w2.is_sent,
            w2.last_message_id,
            w2.last_is_sent
        ),
        (Some(sent_msg), Some(true), Some(recv_mid), Some(false))
    );

    // (c) Sent + only 40-msg blocked newer received thread -> Stage 14 keeps sent_last.
    let sent_only = insert_contact_with_id(&pool, fixed_uuid(620), link, "r3@cap.example").await?;
    let s_msg = fixed_uuid(621);
    insert_message_row(
        &pool,
        s_msg,
        fixed_uuid(622),
        link,
        None,
        MsgTime::Internal(at(3)),
        true,
    )
    .await?;
    add_recipient_id(&pool, s_msg, sent_only).await?;
    seed_blocked_received_thread(&pool, link, sent_only, blocker, 40, at(10)).await?;
    let w3 = scan_witnesses(&pool, team, link, "r3@cap.example").await?;
    assert_eq!(
        (w3.first_message_id, w3.last_message_id, w3.last_is_sent),
        (Some(s_msg), Some(s_msg), Some(true))
    );

    // (d) All 40 received messages blocked -> Stage 12 returns None.
    let all_blocked =
        insert_contact_with_id(&pool, fixed_uuid(630), link, "r4@cap.example").await?;
    seed_blocked_received_thread(&pool, link, all_blocked, blocker, 40, at(1)).await?;
    assert_eq!(
        scan(&pool, team, link, "r4@cap.example").await?,
        (None, None, None)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sent_cap_fallback_stage10_handoff_and_precedence_match_reference(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'blocked.example')",
        team
    )
    .execute(&pool)
    .await?;
    let blocker = insert_contact_with_id(&pool, fixed_uuid(700), link, "x@blocked.example").await?;

    // (a) 40 blocked sent messages + 0 eligible sent + 2 eligible received:
    // Stage 0 misses -> Stage 10 finds no eligible sent -> hands off to Stage 2
    // capped received scan.
    let handoff = insert_contact_with_id(&pool, fixed_uuid(701), link, "s10a@cap.example").await?;
    seed_bulk_blocked_sent_messages(&pool, link, handoff, blocker, 40, at(1)).await?;
    let recv_first = fixed_uuid(702);
    let recv_last = fixed_uuid(703);
    insert_message_row(
        &pool,
        recv_first,
        fixed_uuid(704),
        link,
        Some(handoff),
        MsgTime::Internal(at(5)),
        false,
    )
    .await?;
    insert_message_row(
        &pool,
        recv_last,
        fixed_uuid(705),
        link,
        Some(handoff),
        MsgTime::Internal(at(8)),
        false,
    )
    .await?;
    let w_handoff = scan_witnesses(&pool, team, link, "s10a@cap.example").await?;
    assert_eq!(
        (
            w_handoff.first_at,
            w_handoff.first_message_id,
            w_handoff.is_sent,
            w_handoff.last_at,
            w_handoff.last_message_id,
            w_handoff.last_is_sent,
        ),
        (
            Some(at(5)),
            Some(recv_first),
            Some(false),
            Some(at(8)),
            Some(recv_last),
            Some(false),
        )
    );

    // (b) 40 blocked sent + eligible sent #41 + earlier eligible received +
    // later eligible received: Stage 10 picks sent #41 (sent-first beats the
    // earlier received message) without scanning earliest received, while
    // Stage 4 still picks the later received message for last_at.
    let sent_wins =
        insert_contact_with_id(&pool, fixed_uuid(710), link, "s10b@cap.example").await?;
    seed_bulk_blocked_sent_messages(&pool, link, sent_wins, blocker, 40, at(1)).await?;
    let elig_sent = fixed_uuid(711);
    insert_message_row(
        &pool,
        elig_sent,
        fixed_uuid(712),
        link,
        None,
        MsgTime::Internal(at(6)),
        true,
    )
    .await?;
    add_recipient_id(&pool, elig_sent, sent_wins).await?;
    let earlier_recv = fixed_uuid(713);
    insert_message_row(
        &pool,
        earlier_recv,
        fixed_uuid(714),
        link,
        Some(sent_wins),
        MsgTime::Internal(at(2)),
        false,
    )
    .await?;
    let later_recv = fixed_uuid(715);
    insert_message_row(
        &pool,
        later_recv,
        fixed_uuid(716),
        link,
        Some(sent_wins),
        MsgTime::Internal(at(9)),
        false,
    )
    .await?;
    let w_sent = scan_witnesses(&pool, team, link, "s10b@cap.example").await?;
    assert_eq!(
        (
            w_sent.first_at,
            w_sent.first_message_id,
            w_sent.is_sent,
            w_sent.last_at,
            w_sent.last_message_id,
            w_sent.last_is_sent,
        ),
        (
            Some(at(6)),
            Some(elig_sent),
            Some(true),
            Some(at(9)),
            Some(later_recv),
            Some(false),
        )
    );

    // (c) Large contact (> 200 recipient rows) hitting Stage 0 -> Stage 10 ->
    // Stage 2 -> Stage 12 where an otherwise eligible received thread also has
    // a provider_missing sent message: Stage 12's sent-thread anti-join must
    // ignore provider_missing sent rows and still return the eligible received
    // message.
    let pm_contact =
        insert_contact_with_id(&pool, fixed_uuid(720), link, "s10c@cap.example").await?;
    seed_bulk_blocked_sent_messages(&pool, link, pm_contact, blocker, 210, at(1)).await?;
    seed_blocked_received_thread(&pool, link, pm_contact, blocker, 40, at(2)).await?;
    let pm_sent_msg = fixed_uuid(721);
    let shared_elig_thread = fixed_uuid(722);
    let elig_recv_msg = fixed_uuid(723);
    insert_message_row(
        &pool,
        pm_sent_msg,
        shared_elig_thread,
        link,
        None,
        MsgTime::Internal(at(5)),
        true,
    )
    .await?;
    add_recipient_id(&pool, pm_sent_msg, pm_contact).await?;
    sqlx::query!(
        r#"UPDATE email_messages SET mailbox_state = '{"provider_missing":true}'::jsonb WHERE id = $1"#,
        pm_sent_msg
    )
    .execute(&pool)
    .await?;
    insert_message_row(
        &pool,
        elig_recv_msg,
        shared_elig_thread,
        link,
        Some(pm_contact),
        MsgTime::Internal(at(7)),
        false,
    )
    .await?;
    let w_pm = scan_witnesses(&pool, team, link, "s10c@cap.example").await?;
    assert_eq!(
        (
            w_pm.first_at,
            w_pm.first_message_id,
            w_pm.is_sent,
            w_pm.last_at,
            w_pm.last_message_id,
            w_pm.last_is_sent,
        ),
        (
            Some(at(7)),
            Some(elig_recv_msg),
            Some(false),
            Some(at(7)),
            Some(elig_recv_msg),
            Some(false),
        )
    );
    Ok(())
}

async fn seed_shared_blocked_sent_and_received_thread(
    pool: &PgPool,
    link: Uuid,
    target_contact: Uuid,
    blocker_contact: Uuid,
    thread_id: Uuid,
    sent_count: usize,
    recv_count: usize,
    sent_start: DateTime<Utc>,
    recv_start: DateTime<Utc>,
) -> anyhow::Result<()> {
    let sent_ids: Vec<Uuid> = (0..sent_count).map(|_| Uuid::now_v7()).collect();
    let recv_ids: Vec<Uuid> = (0..recv_count).map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread_id,
        link
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"WITH seq AS (
               SELECT u.message_id,
                      $3::timestamptz + make_interval(secs => u.g) AS ts
               FROM unnest($2::uuid[]) WITH ORDINALITY AS u(message_id, g)
           ), ins_messages AS (
               INSERT INTO email_messages
                   (id, thread_id, link_id, internal_date_ts, created_at, is_sent, is_draft)
               SELECT message_id, $4, $1, ts, ts, TRUE, FALSE FROM seq
           ), ins_target AS (
               INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
               SELECT message_id, $5, 'TO' FROM seq
           )
           INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
           SELECT message_id, $6, 'CC' FROM seq"#,
        link,
        &sent_ids,
        sent_start,
        thread_id,
        target_contact,
        blocker_contact
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"WITH seq AS (
               SELECT u.message_id,
                      $3::timestamptz + make_interval(secs => u.g) AS ts
               FROM unnest($2::uuid[]) WITH ORDINALITY AS u(message_id, g)
           )
           INSERT INTO email_messages
               (id, thread_id, link_id, from_contact_id, internal_date_ts, created_at, is_sent, is_draft)
           SELECT message_id, $4, $1, $5, ts, ts, FALSE, FALSE FROM seq"#,
        link,
        &recv_ids,
        recv_start,
        thread_id,
        target_contact
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stage2_skips_failed_sent_threads_and_preserves_fallback_cap(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'blocked.example')",
        team
    )
    .execute(&pool)
    .await?;
    let blocker = insert_contact_with_id(&pool, fixed_uuid(800), link, "x@blocked.example").await?;

    // (a) 33 blocked sent + 33 received in the SAME blocked thread T1, plus an
    // eligible received message in T2 after T1: Stage 10 rejects T1, Stage 2
    // skips T1 via failed_sent_threads without breaking the 32-row fallback
    // check, and Stage 12 selects T2.
    let overflow = insert_contact_with_id(&pool, fixed_uuid(801), link, "s2a@cap.example").await?;
    seed_shared_blocked_sent_and_received_thread(
        &pool,
        link,
        overflow,
        blocker,
        fixed_uuid(802),
        33,
        33,
        at(1),
        at(2),
    )
    .await?;
    let elig_after_cap = fixed_uuid(803);
    let elig_after_thread = fixed_uuid(804);
    insert_message_row(
        &pool,
        elig_after_cap,
        elig_after_thread,
        link,
        Some(overflow),
        MsgTime::Internal(at(8)),
        false,
    )
    .await?;
    let w_overflow = scan_witnesses(&pool, team, link, "s2a@cap.example").await?;
    assert_eq!(
        (
            w_overflow.first_at,
            w_overflow.first_message_id,
            w_overflow.first_thread_id,
            w_overflow.is_sent,
            w_overflow.last_message_id,
            w_overflow.last_is_sent,
        ),
        (
            Some(at(8)),
            Some(elig_after_cap),
            Some(elig_after_thread),
            Some(false),
            Some(elig_after_cap),
            Some(false),
        )
    );

    // (b) 33 blocked sent + 5 received in the SAME blocked thread T1, plus an
    // eligible received message in T2 inside Stage 2's 32-row window: Stage 2
    // skips T1 via failed_sent_threads and selects T2 directly without entering
    // Stage 12.
    let in_window = insert_contact_with_id(&pool, fixed_uuid(810), link, "s2b@cap.example").await?;
    seed_shared_blocked_sent_and_received_thread(
        &pool,
        link,
        in_window,
        blocker,
        fixed_uuid(811),
        33,
        5,
        at(1),
        at(2),
    )
    .await?;
    let elig_in_window = fixed_uuid(812);
    let elig_in_window_thread = fixed_uuid(813);
    insert_message_row(
        &pool,
        elig_in_window,
        elig_in_window_thread,
        link,
        Some(in_window),
        MsgTime::Internal(at(6)),
        false,
    )
    .await?;
    let w_window = scan_witnesses(&pool, team, link, "s2b@cap.example").await?;
    assert_eq!(
        (
            w_window.first_at,
            w_window.first_message_id,
            w_window.first_thread_id,
            w_window.is_sent,
            w_window.last_message_id,
            w_window.last_is_sent,
        ),
        (
            Some(at(6)),
            Some(elig_in_window),
            Some(elig_in_window_thread),
            Some(false),
            Some(elig_in_window),
            Some(false),
        )
    );

    // (c) 33 blocked sent + 32 received in the SAME blocked thread T1 and no
    // other threads: Stage 2 skips T1 and terminates with None.
    let none_left = insert_contact_with_id(&pool, fixed_uuid(820), link, "s2c@cap.example").await?;
    seed_shared_blocked_sent_and_received_thread(
        &pool,
        link,
        none_left,
        blocker,
        fixed_uuid(821),
        33,
        32,
        at(1),
        at(2),
    )
    .await?;
    assert_eq!(
        scan(&pool, team, link, "s2c@cap.example").await?,
        (None, None, None)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_co_participants_past_every_cap_match_reference(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    let person = repo
        .create_contact_for_team(
            &team,
            Some("secret@quiet.example"),
            "[dev-verify] Private person",
            Utc::now(),
        )
        .await?;
    sqlx::query!(
        "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
        person.id,
        OWNER,
    )
    .execute(&pool)
    .await?;
    let private =
        insert_contact_with_id(&pool, fixed_uuid(800), link, "secret@quiet.example").await?;

    // (a) Large sent history whose 35 earliest and 35 latest threads carry a
    // private co-recipient: stages 10 and 11 must skip them with no blocklist.
    let sent = insert_contact_with_id(&pool, fixed_uuid(801), link, "p1@cap.example").await?;
    seed_bulk_blocked_sent_messages(&pool, link, sent, private, 35, at(1)).await?;
    let sent_first = fixed_uuid(802);
    insert_message_row(
        &pool,
        sent_first,
        fixed_uuid(803),
        link,
        None,
        MsgTime::Internal(at(4)),
        true,
    )
    .await?;
    add_recipient_id(&pool, sent_first, sent).await?;
    seed_bulk_messages(&pool, link, Some(sent), 250, at(5), 1, true).await?;
    let sent_last = fixed_uuid(804);
    insert_message_row(
        &pool,
        sent_last,
        fixed_uuid(805),
        link,
        None,
        MsgTime::Internal(at(7)),
        true,
    )
    .await?;
    add_recipient_id(&pool, sent_last, sent).await?;
    seed_bulk_blocked_sent_messages(&pool, link, sent, private, 35, at(10)).await?;
    let w = scan_witnesses(&pool, team, link, "p1@cap.example").await?;
    assert_eq!(
        (w.first_message_id, w.last_message_id),
        (Some(sent_first), Some(sent_last))
    );

    // (b) Received history behind 40-message private threads at both ends
    // (stages 12 and 14).
    let received = insert_contact_with_id(&pool, fixed_uuid(810), link, "p2@cap.example").await?;
    seed_blocked_received_thread(&pool, link, received, private, 40, at(1)).await?;
    let received_first = fixed_uuid(811);
    let received_last = fixed_uuid(812);
    insert_message_row(
        &pool,
        received_first,
        fixed_uuid(813),
        link,
        Some(received),
        MsgTime::Internal(at(4)),
        false,
    )
    .await?;
    insert_message_row(
        &pool,
        received_last,
        fixed_uuid(814),
        link,
        Some(received),
        MsgTime::Internal(at(7)),
        false,
    )
    .await?;
    seed_blocked_received_thread(&pool, link, received, private, 40, at(10)).await?;
    let w = scan_witnesses(&pool, team, link, "p2@cap.example").await?;
    assert_eq!(
        (w.first_message_id, w.last_message_id, w.is_sent),
        (Some(received_first), Some(received_last), Some(false))
    );

    // (c) Every candidate thread has a private co-participant.
    let withheld = insert_contact_with_id(&pool, fixed_uuid(820), link, "p3@cap.example").await?;
    seed_bulk_blocked_sent_messages(&pool, link, withheld, private, 250, at(1)).await?;
    seed_blocked_received_thread(&pool, link, withheld, private, 40, at(12)).await?;
    assert_eq!(
        scan(&pool, team, link, "p3@cap.example").await?,
        (None, None, None)
    );
    Ok(())
}
