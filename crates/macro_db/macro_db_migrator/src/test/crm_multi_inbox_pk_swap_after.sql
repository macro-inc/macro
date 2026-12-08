-- Verify Step 2b PK swap, incarnation ownership immutability, and updated
-- crm_email_thread_allowed for primary, secondary, and promoted shared inboxes.
-- Uses fixtures seeded by crm_multi_inbox_before.sql.
DO $$
DECLARE
    team1        CONSTANT UUID := '11111111-1111-1111-1111-111111111111';
    u1           CONSTANT TEXT := 'macro|user-0001@example.com';
    u2           CONSTANT TEXT := 'macro|user-0002@example.com';
    shared_macro CONSTANT TEXT := 'macro|sales@team1.example.com';
    l1_sec       CONSTANT UUID := '00000000-0000-0000-0002-000000000001';
    l2_pri       CONSTANT UUID := '00000000-0000-0000-0001-000000000002';
    l2_sec       CONSTANT UUID := '00000000-0000-0000-0002-000000000002';
    l_shared1    CONSTANT UUID := '00000000-0000-0000-0009-000000000001';
    t2_pri       CONSTANT UUID := '00000000-0000-0000-0003-000000000012';
    t2_sec       CONSTANT UUID := '00000000-0000-0000-0003-000000000022';
    t_shared1    CONSTANT UUID := '00000000-0000-0000-0003-000000000091';
    inc_sec      CONSTANT UUID := '00000000-0000-0000-0004-000000000101';
    inc_sec2     CONSTANT UUID := '00000000-0000-0000-0004-000000000102';
    inc_sh       CONSTANT UUID := '00000000-0000-0000-0004-000000000103';
    w_sec        CONSTANT UUID := '00000000-0000-0000-0005-000000000101';
    p_sec        CONSTANT UUID := '00000000-0000-0000-0006-000000000101';
    ctx_sec      CONSTANT UUID := '00000000-0000-0000-0006-000000000102';
    pk_cols      TEXT;
BEGIN
    -- 1. Verify all four primary keys are now keyed by (team_id, link_id) / (team_id, mailbox_link_id).
    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_consent'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,link_id' THEN
        RAISE EXCEPTION 'crm_email_consent PK expected team_id,link_id, got %', pk_cols;
    END IF;

    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_backfill_outbox'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,mailbox_link_id' THEN
        RAISE EXCEPTION 'crm_email_backfill_outbox PK expected team_id,mailbox_link_id, got %', pk_cols;
    END IF;

    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_policy_work'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,link_id' THEN
        RAISE EXCEPTION 'crm_email_policy_work PK expected team_id,link_id, got %', pk_cols;
    END IF;

    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_policy_previews'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,link_id' THEN
        RAISE EXCEPTION 'crm_email_policy_previews PK expected team_id,link_id, got %', pk_cols;
    END IF;

    -- 2. Same user (u1) can hold simultaneous consent, work, preview, and outbox rows
    --    for both primary (l1_pri) and secondary (l1_sec) mailboxes.
    INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, consent_incarnation)
    VALUES (team1, u1, 'member', l1_sec, inc_sec);
    UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = team1 AND link_id = l1_sec;

    INSERT INTO crm_email_policy_work (team_id, user_id, work_id, link_id, consent_incarnation, policy_version)
    VALUES (team1, u1, w_sec, l1_sec, inc_sec, 1);
    INSERT INTO crm_email_policy_previews
        (team_id, user_id, preview_id, link_id, consent_incarnation, policy_version, context_id, definition, expires_at)
    VALUES (team1, u1, p_sec, l1_sec, inc_sec, 1, ctx_sec, '{}'::jsonb, now() + interval '5 minutes');
    INSERT INTO crm_email_backfill_outbox
        (team_id, user_id, mailbox_link_id, link_id, consent_incarnation, policy_version, work_id)
    VALUES (team1, u1, l1_sec, l1_sec, inc_sec, 1, w_sec);

    -- 3. Opt-in secondary mailbox for u2 enables t2_sec without disturbing t2_pri.
    IF NOT crm_email_thread_allowed(team1, t2_pri) THEN
        RAISE EXCEPTION 'u2 primary thread must stay allowed';
    END IF;
    IF crm_email_thread_allowed(team1, t2_sec) THEN
        RAISE EXCEPTION 'unenrolled u2 secondary thread must remain disallowed';
    END IF;

    INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, consent_incarnation)
    VALUES (team1, u2, 'member', l2_sec, inc_sec2);
    UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = team1 AND link_id = l2_sec;

    IF NOT crm_email_thread_allowed(team1, t2_sec) THEN
        RAISE EXCEPTION 'opted-in u2 secondary thread must be allowed';
    END IF;

    -- 4. Consent row rejects mutating owner_kind, and partial index exists for active shared inboxes.
    BEGIN
        UPDATE crm_email_consent SET owner_kind = 'shared' WHERE team_id = team1 AND link_id = l1_sec;
        RAISE EXCEPTION 'mutating owner_kind on consent should fail';
    EXCEPTION WHEN SQLSTATE '55000' THEN
        NULL;
    END;

    IF NOT EXISTS (
        SELECT 1 FROM pg_indexes
         WHERE schemaname = 'public'
           AND tablename = 'crm_email_consent'
           AND indexname = 'crm_email_consent_team_shared_active_idx'
    ) THEN
        RAISE EXCEPTION 'missing crm_email_consent_team_shared_active_idx';
    END IF;

    -- 5. Promoted shared inbox thread allowed iff enrolled AND a team member holds macro_user_links.
    INSERT INTO email_contacts (id, link_id, email_address)
    VALUES ('00000000-0000-0000-cccc-000000000091', l_shared1, 'prospect@client.example.com');
    INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, is_draft)
    VALUES ('00000000-0000-0000-dddd-000000000091', t_shared1, l_shared1, '00000000-0000-0000-cccc-000000000091', FALSE);

    IF crm_email_thread_allowed(team1, t_shared1) THEN
        RAISE EXCEPTION 'unenrolled shared inbox thread must not be allowed';
    END IF;

    INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, consent_incarnation)
    VALUES (team1, shared_macro, 'shared', l_shared1, inc_sh);
    UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = team1 AND link_id = l_shared1;

    -- No team1 delegate yet -> must remain disallowed.
    IF crm_email_thread_allowed(team1, t_shared1) THEN
        RAISE EXCEPTION 'shared inbox without a team delegate must not be allowed';
    END IF;

    -- Connect u1 (member of team1) as delegate -> allowed.
    INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
    VALUES (u1, shared_macro, l_shared1);
    IF NOT crm_email_thread_allowed(team1, t_shared1) THEN
        RAISE EXCEPTION 'enrolled shared inbox with team delegate must be allowed';
    END IF;

    -- Removing all team1 delegates revokes access immediately.
    DELETE FROM macro_user_links WHERE link_id = l_shared1 AND child_macro_id = shared_macro;
    IF crm_email_thread_allowed(team1, t_shared1) THEN
        RAISE EXCEPTION 'shared inbox after last team delegate detaches must not be allowed';
    END IF;

    -- 6. Deleting the last delegate from team_user revokes shared consent atomically,
    --    marks orphan_teardown_pending = TRUE, and writes a withdrawn audit row.
    INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
    VALUES (u2, shared_macro, l_shared1);
    DELETE FROM team_user WHERE team_id = team1 AND user_id = u2;
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_consent
         WHERE team_id = team1 AND link_id = l_shared1 AND owner_kind = 'shared'
           AND NOT enabled AND NOT selected_enabled AND orphan_teardown_pending
    ) THEN
        RAISE EXCEPTION 'deleting last delegate from team_user must revoke shared consent and mark orphan_teardown_pending';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_policy_audit
         WHERE team_id = team1 AND link_id = l_shared1 AND owner_kind = 'shared'
           AND action = 'withdrawn' AND actor_kind = 'system' AND actor_user_id = u2
    ) THEN
        RAISE EXCEPTION 'deleting last delegate from team_user must record system withdrawn audit event';
    END IF;
END $$;
