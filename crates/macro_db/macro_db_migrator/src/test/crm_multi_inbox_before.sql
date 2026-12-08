-- Seed pre-migration state right before 20261208123033 across all 9 CRM email tables,
-- spanning >1,000 consent rows (2 backfill pages), modern + legacy + dead-orphan outbox
-- rows, active rule revisions, audit/idempotency/exclusion rows, and a promoted shared mailbox.
DO $$
DECLARE
    team1 CONSTANT UUID := '11111111-1111-1111-1111-111111111111';
    team2 CONSTANT UUID := '22222222-2222-2222-2222-222222222222';
    u1 CONSTANT TEXT := 'macro|user-0001@example.com';
    u2 CONSTANT TEXT := 'macro|user-0002@example.com';
    u3 CONSTANT TEXT := 'macro|user-0003@example.com';
    u4 CONSTANT TEXT := 'macro|user-0004@example.com';
    u5 CONSTANT TEXT := 'macro|user-0005@example.com';
    u2_owner CONSTANT TEXT := 'macro|user-1050@example.com';
    outsider CONSTANT TEXT := 'macro|outsider@other.example.com';
    shared_macro CONSTANT TEXT := 'macro|sales@team1.example.com';
    shared_macro2 CONSTANT TEXT := 'macro|support@team2.example.com';
    l1_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000001';
    l1_sec CONSTANT UUID := '00000000-0000-0000-0002-000000000001';
    l2_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000002';
    l2_sec CONSTANT UUID := '00000000-0000-0000-0002-000000000002';
    l3_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000003';
    l5_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000005';
    l_shared1 CONSTANT UUID := '00000000-0000-0000-0009-000000000001';
    l_shared2 CONSTANT UUID := '00000000-0000-0000-0009-000000000002';
    l_outsider CONSTANT UUID := '00000000-0000-0000-0009-000000000009';
    t1_excl CONSTANT UUID := '00000000-0000-0000-0003-000000000003';
    t2_pri CONSTANT UUID := '00000000-0000-0000-0003-000000000012';
    t2_sec CONSTANT UUID := '00000000-0000-0000-0003-000000000022';
    t_shared1 CONSTANT UUID := '00000000-0000-0000-0003-000000000091';
    t_shared2 CONSTANT UUID := '00000000-0000-0000-0003-000000000092';
    inc1 CONSTANT UUID := '00000000-0000-0000-0004-000000000001';
    work1 CONSTANT UUID := '00000000-0000-0000-0005-000000000001';
    prev1 CONSTANT UUID := '00000000-0000-0000-0006-000000000001';
    ctx1 CONSTANT UUID := '00000000-0000-0000-0006-000000000002';
    evt1 CONSTANT UUID := '00000000-0000-0000-0007-000000000001';
    req1 CONSTANT UUID := '00000000-0000-0000-0008-000000000001';
BEGIN
    -- Users 1..1103
    INSERT INTO macro_user (id, username, email, stripe_customer_id)
    SELECT ('00000000-0000-0000-aaaa-' || lpad(to_hex(n), 12, '0'))::uuid,
           'macro|user-' || lpad(n::text, 4, '0') || '@example.com',
           'user-' || lpad(n::text, 4, '0') || '@example.com',
           'stripe_user_' || n
    FROM generate_series(1, 1103) n;

    INSERT INTO "User" (id, email, macro_user_id)
    SELECT 'macro|user-' || lpad(n::text, 4, '0') || '@example.com',
           'user-' || lpad(n::text, 4, '0') || '@example.com',
           ('00000000-0000-0000-aaaa-' || lpad(to_hex(n), 12, '0'))::uuid
    FROM generate_series(1, 1103) n;

    -- Non-member human + two promoted shared mailbox stubs
    INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
        ('00000000-0000-0000-bbbb-000000000001', outsider, 'outsider@other.example.com', 'stripe_outsider'),
        ('00000000-0000-0000-bbbb-000000000002', shared_macro, 'sales@team1.example.com', 'stripe_shared1'),
        ('00000000-0000-0000-bbbb-000000000003', shared_macro2, 'support@team2.example.com', 'stripe_shared2');
    INSERT INTO "User" (id, email, macro_user_id) VALUES
        (outsider, 'outsider@other.example.com', '00000000-0000-0000-bbbb-000000000001'),
        (shared_macro, 'sales@team1.example.com', '00000000-0000-0000-bbbb-000000000002'),
        (shared_macro2, 'support@team2.example.com', '00000000-0000-0000-bbbb-000000000003');
    INSERT INTO promoted_shared_mailboxes (macro_id) VALUES (shared_macro), (shared_macro2);

    -- Two teams + memberships
    INSERT INTO team (id, name, owner_id) VALUES
        (team1, 'Team One', u1),
        (team2, 'Team Two', u2_owner);

    INSERT INTO team_user (team_id, user_id, team_role)
    SELECT CASE WHEN n < 1050 THEN team1 ELSE team2 END,
           'macro|user-' || lpad(n::text, 4, '0') || '@example.com',
           CASE WHEN n IN (1, 1050) THEN 'owner'::team_role ELSE 'member'::team_role END
    FROM generate_series(1, 1103) n;

    -- Primary links for all users except user-0004 (used for dead legacy orphan test)
    INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
    SELECT ('00000000-0000-0000-0001-' || lpad(to_hex(n), 12, '0'))::uuid,
           'macro|user-' || lpad(n::text, 4, '0') || '@example.com',
           'fa_pri_' || n,
           'user-' || lpad(n::text, 4, '0') || '@example.com',
           'GMAIL'
    FROM generate_series(1, 1103) n
    WHERE n <> 4;

    -- Secondary links for user-0001 and user-0002 + promoted shared links + outsider link
    INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES
        (l1_sec, u1, 'fa_sec_1', 'alt-1@other.example.com', 'GMAIL'),
        (l2_sec, u2, 'fa_sec_2', 'alt-2@other.example.com', 'GMAIL'),
        (l_shared1, shared_macro, 'fa_shared_1', 'sales@team1.example.com', 'GMAIL'),
        (l_shared2, shared_macro2, 'fa_shared_2', 'support@team2.example.com', 'GMAIL'),
        (l_outsider, outsider, 'fa_outsider', 'outsider@other.example.com', 'GMAIL');

    -- Threads + non-draft messages for thread-access and exclusion verification
    INSERT INTO email_threads (id, link_id) VALUES
        (t1_excl, l1_pri),
        (t2_pri, l2_pri),
        (t2_sec, l2_sec),
        (t_shared1, l_shared1),
        (t_shared2, l_shared2);

    INSERT INTO email_contacts (id, link_id, email_address) VALUES
        ('00000000-0000-0000-cccc-000000000001', l2_pri, 'prospect@client.example.com'),
        ('00000000-0000-0000-cccc-000000000002', l2_sec, 'prospect@client.example.com'),
        ('00000000-0000-0000-cccc-000000000003', l1_pri, 'prospect@client.example.com');

    INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, is_draft) VALUES
        ('00000000-0000-0000-dddd-000000000001', t2_pri, l2_pri, '00000000-0000-0000-cccc-000000000001', FALSE),
        ('00000000-0000-0000-dddd-000000000002', t2_sec, l2_sec, '00000000-0000-0000-cccc-000000000002', FALSE),
        ('00000000-0000-0000-dddd-000000000003', t1_excl, l1_pri, '00000000-0000-0000-cccc-000000000003', FALSE);

    -- Rule revision + modern selected consent for user-0001
    INSERT INTO crm_email_rule_revisions (team_id, user_id, revision, link_id, schema_version, definition)
    VALUES (team1, u1, 1, l1_pri, 1, '{"domains":["client.example.com"]}'::jsonb);

    INSERT INTO crm_email_consent (team_id, user_id, link_id, consent_incarnation)
    VALUES (team1, u1, l1_pri, inc1);
    UPDATE crm_email_consent
    SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1
    WHERE team_id = team1 AND user_id = u1;
    -- Pin updated_at and record expected policy_version (= 1 after one state update)
    UPDATE crm_email_consent SET updated_at = '2026-01-15T00:00:00Z'
    WHERE team_id = team1 AND user_id = u1;

    -- Legacy all-mail consent for user-0002
    INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled, updated_at)
    VALUES (team1, u2, l2_pri, TRUE, '2026-01-10T00:00:00Z');

    -- Bulk consent rows (1,098 more -> 1,100 total across 2 backfill pages)
    INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled, updated_at)
    SELECT CASE WHEN n < 1050 THEN team1 ELSE team2 END,
           'macro|user-' || lpad(n::text, 4, '0') || '@example.com',
           ('00000000-0000-0000-0001-' || lpad(to_hex(n), 12, '0'))::uuid,
           (n % 2 = 0),
           '2026-01-20T00:00:00Z'
    FROM generate_series(6, 1103) n;

    -- Outbox rows: modern (u1), legacy-with-consent (u2), legacy-primary-only (u3),
    -- dead legacy orphan (u4, no link), dead modern orphan (u5, deleted link_id)
    INSERT INTO crm_email_backfill_outbox
        (team_id, user_id, link_id, consent_incarnation, policy_version, work_id)
    VALUES
        (team1, u1, l1_pri, inc1, 1, work1),
        (team1, u2, NULL, NULL, NULL, NULL),
        (team1, u3, NULL, NULL, NULL, NULL),
        (team1, u4, NULL, NULL, NULL, NULL),
        (team1, u5, '99999999-9999-9999-9999-999999999999', inc1, 1, work1);

    -- Work, preview, audit, idempotency, thread exclusion, source events for user-0001
    INSERT INTO crm_email_policy_work
        (team_id, user_id, work_id, link_id, consent_incarnation, policy_version)
    VALUES (team1, u1, work1, l1_pri, inc1, 1);

    INSERT INTO crm_email_policy_previews
        (team_id, user_id, preview_id, link_id, consent_incarnation, policy_version, context_id, definition, expires_at)
    VALUES (team1, u1, prev1, l1_pri, inc1, 1, ctx1, '{}'::jsonb, now() + interval '1 hour');

    INSERT INTO crm_email_policy_audit
        (team_id, user_id, event_id, link_id, consent_incarnation, policy_version, action, actor_kind, next_revision)
    VALUES (team1, u1, evt1, l1_pri, inc1, 1, 'rules_activated', 'member', 1);

    INSERT INTO crm_email_policy_idempotency
        (team_id, user_id, consent_incarnation, request_id, link_id, expected_policy_version, policy_version, request_hash, outcome)
    VALUES (team1, u1, inc1, req1, l1_pri, 0, 1, decode(repeat('ab', 32), 'hex'), '{"ok":true}'::jsonb);

    INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id)
    VALUES (team1, u1, l1_pri, t1_excl);

    INSERT INTO crm_email_policy_source_events (event_id, team_id, source_kind, source_id)
    VALUES ('00000000-0000-0000-eeee-000000000001', team1, 'team', team1);

    -- Verify pre-migration thread eligibility baseline
    IF NOT crm_email_thread_allowed(team1, t2_pri) THEN
        RAISE EXCEPTION 'expected user-0002 primary thread to be allowed before migration';
    END IF;
    IF crm_email_thread_allowed(team1, t2_sec) THEN
        RAISE EXCEPTION 'expected user-0002 secondary thread to be denied before migration';
    END IF;
    IF crm_email_thread_allowed(team1, t1_excl) THEN
        RAISE EXCEPTION 'expected excluded thread to be denied before migration';
    END IF;
END $$;
