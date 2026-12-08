-- Verify 1:1 row mapping, zero behavior drift, index/constraint validity,
-- immutability guards, legacy writer compatibility, shared-inbox schema readiness,
-- and all four ON DELETE CASCADE paths (team_user, promoted_shared_mailboxes, email_links, team).
DO $$
DECLARE
    team1 CONSTANT UUID := '11111111-1111-1111-1111-111111111111';
    team2 CONSTANT UUID := '22222222-2222-2222-2222-222222222222';
    u1 CONSTANT TEXT := 'macro|user-0001@example.com';
    u2 CONSTANT TEXT := 'macro|user-0002@example.com';
    u3 CONSTANT TEXT := 'macro|user-0003@example.com';
    u4 CONSTANT TEXT := 'macro|user-0004@example.com';
    u5 CONSTANT TEXT := 'macro|user-0005@example.com';
    u6 CONSTANT TEXT := 'macro|user-0006@example.com';
    u2_owner CONSTANT TEXT := 'macro|user-1050@example.com';
    outsider CONSTANT TEXT := 'macro|outsider@other.example.com';
    shared_macro CONSTANT TEXT := 'macro|sales@team1.example.com';
    shared_macro2 CONSTANT TEXT := 'macro|support@team2.example.com';
    l1_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000001';
    l2_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000002';
    l3_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000003';
    l3_new CONSTANT UUID := '00000000-0000-0000-0002-000000000003';
    l3_temp CONSTANT UUID := '00000000-0000-0000-0002-000000000013';
    l6_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000006';
    l_shared1 CONSTANT UUID := '00000000-0000-0000-0009-000000000001';
    l_shared2 CONSTANT UUID := '00000000-0000-0000-0009-000000000002';
    l_outsider CONSTANT UUID := '00000000-0000-0000-0009-000000000009';
    t1_excl CONSTANT UUID := '00000000-0000-0000-0003-000000000003';
    t2_pri CONSTANT UUID := '00000000-0000-0000-0003-000000000012';
    t2_sec CONSTANT UUID := '00000000-0000-0000-0003-000000000022';
    t_shared1 CONSTANT UUID := '00000000-0000-0000-0003-000000000091';
    t_shared2 CONSTANT UUID := '00000000-0000-0000-0003-000000000092';
    inc_s1 CONSTANT UUID := '00000000-0000-0000-0004-000000000091';
    inc_s2 CONSTANT UUID := '00000000-0000-0000-0004-000000000092';
    work_s1 CONSTANT UUID := '00000000-0000-0000-0005-000000000091';
    prev_s1 CONSTANT UUID := '00000000-0000-0000-0006-000000000091';
    ctx_s1 CONSTANT UUID := '00000000-0000-0000-0006-000000000092';
    evt_s1 CONSTANT UUID := '00000000-0000-0000-0007-000000000091';
    req_s1 CONSTANT UUID := '00000000-0000-0000-0008-000000000091';
    cnt BIGINT;
    idx TEXT;
    err_constraint TEXT;
BEGIN
    -- 1. Exact 1:1 row mapping across all 8 tables (1,100 seeded + 1 legacy u3 = 1,101 consent)
    SELECT count(*) INTO cnt FROM crm_email_consent;
    IF cnt <> 1101 THEN
        RAISE EXCEPTION 'expected 1101 consent rows, got %', cnt;
    END IF;
    IF EXISTS (
        SELECT 1 FROM crm_email_consent
        WHERE owner_kind <> 'member' OR member_user_id IS DISTINCT FROM user_id OR shared_macro_id IS NOT NULL
    ) THEN
        RAISE EXCEPTION 'consent row did not map 1:1 to member scope';
    END IF;

    -- Backfill must NOT bump policy_version or updated_at on pre-existing consent rows
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_consent
        WHERE team_id = team1 AND user_id = u1
          AND policy_version = 1 AND updated_at = '2026-01-15T00:00:00Z'
    ) THEN
        RAISE EXCEPTION 'backfill mutated user-0001 consent policy_version or updated_at';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_consent
        WHERE team_id = team1 AND user_id = u2
          AND policy_version = 0 AND updated_at = '2026-01-10T00:00:00Z'
    ) THEN
        RAISE EXCEPTION 'backfill mutated user-0002 consent policy_version or updated_at';
    END IF;
    IF EXISTS (
        SELECT 1 FROM crm_email_consent
        WHERE user_id >= 'macro|user-0006@example.com'
          AND (policy_version <> 0 OR updated_at <> '2026-01-20T00:00:00Z')
    ) THEN
        RAISE EXCEPTION 'backfill mutated bulk consent rows';
    END IF;

    -- Outbox: u1 (modern), u2 (legacy -> consent link), u3 (legacy -> consent link),
    -- and u6 (legacy upsert repointed from purged l6_old to live l6_pri) survive;
    -- u4 (dead legacy orphan) and u5 (dead modern orphan with deleted link) were pruned.
    SELECT count(*) INTO cnt FROM crm_email_backfill_outbox;
    IF cnt <> 4 THEN
        RAISE EXCEPTION 'expected 4 surviving outbox rows after pruning 2 dead orphans, got %', cnt;
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox WHERE team_id = team1 AND user_id = u1 AND mailbox_link_id = l1_pri AND link_id = l1_pri
    ) OR NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox WHERE team_id = team1 AND user_id = u2 AND mailbox_link_id = l2_pri AND link_id IS NULL
    ) OR NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox WHERE team_id = team1 AND user_id = u3 AND mailbox_link_id = l3_pri AND link_id IS NULL
    ) OR NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox WHERE team_id = team1 AND user_id = u6 AND mailbox_link_id = l6_pri AND link_id IS NULL
    ) OR EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox WHERE user_id IN (u4, u5)
    ) THEN
        RAISE EXCEPTION 'outbox 1:1 mapping, legacy repointing, or dead-orphan pruning failed';
    END IF;

    -- Remaining 6 tables mapped 1:1
    IF EXISTS (SELECT 1 FROM crm_email_policy_work WHERE member_user_id IS DISTINCT FROM user_id OR shared_macro_id IS NOT NULL)
       OR EXISTS (SELECT 1 FROM crm_email_policy_previews WHERE member_user_id IS DISTINCT FROM user_id OR shared_macro_id IS NOT NULL)
       OR EXISTS (SELECT 1 FROM crm_email_rule_revisions WHERE member_user_id IS DISTINCT FROM user_id OR shared_macro_id IS NOT NULL)
       OR EXISTS (SELECT 1 FROM crm_email_policy_audit WHERE member_user_id IS DISTINCT FROM user_id OR shared_macro_id IS NOT NULL)
       OR EXISTS (SELECT 1 FROM crm_email_policy_idempotency WHERE member_user_id IS DISTINCT FROM user_id OR shared_macro_id IS NOT NULL)
       OR EXISTS (SELECT 1 FROM crm_email_thread_exclusions WHERE member_user_id IS DISTINCT FROM user_id OR shared_macro_id IS NOT NULL) THEN
        RAISE EXCEPTION 'one of the 6 policy/exclusion tables failed 1:1 member mapping';
    END IF;

    -- 2. Zero behavior change on thread eligibility
    IF NOT crm_email_thread_allowed(team1, t2_pri) THEN
        RAISE EXCEPTION 'user-0002 primary thread must remain allowed after Step 1';
    END IF;
    IF crm_email_thread_allowed(team1, t2_sec) THEN
        RAISE EXCEPTION 'user-0002 secondary thread must remain denied after Step 1';
    END IF;
    IF crm_email_thread_allowed(team1, t1_excl) THEN
        RAISE EXCEPTION 'excluded thread must remain denied after Step 1';
    END IF;

    -- 3. Catalog verification: NOT NULL, validated constraints, valid indexes, dropped legacy FKs & procedure
    IF NOT EXISTS (
        SELECT 1 FROM pg_attribute
        WHERE attrelid = 'crm_email_backfill_outbox'::regclass
          AND attname = 'mailbox_link_id' AND attnotnull
    ) THEN
        RAISE EXCEPTION 'crm_email_backfill_outbox.mailbox_link_id is not NOT NULL';
    END IF;
    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid IN (
            'crm_email_consent'::regclass,
            'crm_email_backfill_outbox'::regclass,
            'crm_email_policy_work'::regclass,
            'crm_email_policy_previews'::regclass,
            'crm_email_rule_revisions'::regclass,
            'crm_email_policy_audit'::regclass,
            'crm_email_policy_idempotency'::regclass,
            'crm_email_thread_exclusions'::regclass,
            'crm_email_policy_source_events'::regclass
        ) AND NOT convalidated
    ) THEN
        RAISE EXCEPTION 'found unvalidated constraint on CRM email tables';
    END IF;
    IF EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname LIKE 'crm_email_%_user_id_team_id_fkey'
    ) THEN
        RAISE EXCEPTION 'legacy unconditional team_user FK was not dropped';
    END IF;
    -- Stored generated columns derive member_user_id / shared_macro_id without triggers
    IF NOT EXISTS (
        SELECT 1 FROM pg_attribute
        WHERE attrelid = 'crm_email_consent'::regclass
          AND attname = 'member_user_id' AND attgenerated = 's'
    ) OR NOT EXISTS (
        SELECT 1 FROM pg_attribute
        WHERE attrelid = 'crm_email_consent'::regclass
          AND attname = 'shared_macro_id' AND attgenerated = 's'
    ) THEN
        RAISE EXCEPTION 'member_user_id / shared_macro_id are not stored generated columns';
    END IF;

    FOREACH idx IN ARRAY ARRAY[
        'crm_email_consent_team_link_uidx',
        'crm_email_policy_work_team_link_uidx',
        'crm_email_policy_previews_team_link_uidx',
        'crm_email_backfill_outbox_team_link_uidx'
    ] LOOP
        IF NOT EXISTS (
            SELECT 1 FROM pg_index
            WHERE indexrelid = idx::regclass AND indisvalid AND indisready AND indisunique
        ) THEN
            RAISE EXCEPTION 'unique index % is missing, invalid, or non-unique', idx;
        END IF;
    END LOOP;

    FOREACH idx IN ARRAY ARRAY[
        'crm_email_consent_link_idx',
        'crm_email_policy_previews_due_link',
        'crm_email_backfill_outbox_mailbox_link_idx',
        'crm_email_backfill_outbox_due_link',
        'crm_email_policy_audit_team_link_event_idx',
        'crm_email_consent_member_owner_idx',
        'crm_email_consent_shared_owner_idx',
        'crm_email_backfill_outbox_member_owner_idx',
        'crm_email_backfill_outbox_shared_owner_idx',
        'crm_email_policy_work_member_owner_idx',
        'crm_email_policy_work_shared_owner_idx',
        'crm_email_policy_previews_member_owner_idx',
        'crm_email_policy_previews_shared_owner_idx',
        'crm_email_rule_revisions_member_owner_idx',
        'crm_email_rule_revisions_shared_owner_idx',
        'crm_email_policy_audit_member_owner_idx',
        'crm_email_policy_audit_shared_owner_idx',
        'crm_email_policy_idempotency_member_owner_idx',
        'crm_email_policy_idempotency_shared_owner_idx',
        'crm_email_thread_exclusions_member_owner_idx',
        'crm_email_thread_exclusions_shared_owner_idx'
    ] LOOP
        IF NOT EXISTS (
            SELECT 1 FROM pg_index WHERE indexrelid = idx::regclass AND indisvalid AND indisready
        ) THEN
            RAISE EXCEPTION 'index % is missing or invalid', idx;
        END IF;
    END LOOP;

    -- 4. Guardrails: owner_kind flip blocked by FK, CHECKs, member FK, shared FK, unique (team_id, link_id), source_events CHECK
    BEGIN
        UPDATE crm_email_consent SET owner_kind = 'shared' WHERE team_id = team1 AND user_id = u1;
        RAISE EXCEPTION 'expected flipping member row to shared to fail shared FK';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    BEGIN
        INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id)
        VALUES (team1, u3, 'bogus', l_outsider);
        RAISE EXCEPTION 'expected invalid owner_kind to fail';
    EXCEPTION WHEN check_violation THEN NULL;
    END;

    BEGIN
        INSERT INTO crm_email_consent (team_id, user_id, link_id)
        VALUES (team1, outsider, l_outsider);
        RAISE EXCEPTION 'expected non-member default insert to fail member FK';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    BEGIN
        INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id)
        VALUES (team1, outsider, 'shared', l_outsider);
        RAISE EXCEPTION 'expected non-promoted human shared insert to fail shared FK';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    BEGIN
        INSERT INTO crm_email_consent (team_id, user_id, link_id)
        VALUES (team1, u4, l3_pri);
        RAISE EXCEPTION 'expected duplicate (team_id, link_id) to fail unique index';
    EXCEPTION WHEN unique_violation THEN
        GET STACKED DIAGNOSTICS err_constraint = CONSTRAINT_NAME;
        IF err_constraint <> 'crm_email_consent_team_link_uidx' THEN
            RAISE EXCEPTION 'expected crm_email_consent_team_link_uidx violation, got %', err_constraint;
        END IF;
    END;

    BEGIN
        INSERT INTO crm_email_policy_source_events
            (event_id, team_id, source_kind, source_id, after_user_id, after_revision, after_link_id)
        VALUES ('00000000-0000-0000-eeee-000000000002', team1, 'contact', team1, u1, 1, l1_pri);
        RAISE EXCEPTION 'expected after_link_id on contact source event to fail CHECK';
    EXCEPTION WHEN check_violation THEN NULL;
    END;

    INSERT INTO crm_email_policy_source_events
        (event_id, team_id, source_kind, source_id, after_user_id, after_revision, after_link_id)
    VALUES ('00000000-0000-0000-eeee-000000000003', team1, 'team', team1, u1, 1, l1_pri);

    -- 5. Legacy deployed ON CONFLICT (team_id, user_id) writers keep working post-migration
    INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled)
    VALUES (team1, u2, l2_pri, FALSE)
    ON CONFLICT (team_id, user_id) DO UPDATE SET enabled = EXCLUDED.enabled, updated_at = now();
    INSERT INTO crm_email_backfill_outbox (team_id, user_id)
    VALUES (team1, u2)
    ON CONFLICT (team_id, user_id) DO UPDATE SET requested_at = now();

    -- 6. Promoted shared-inbox rows succeed across all 8 tables (NOT in team_user!)
    INSERT INTO crm_email_rule_revisions (team_id, user_id, owner_kind, revision, link_id, schema_version, definition)
    VALUES (team1, shared_macro, 'shared', 1, l_shared1, 1, '{"domains":["client.example.com"]}'::jsonb);

    INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, consent_incarnation)
    VALUES (team1, shared_macro, 'shared', l_shared1, inc_s1);
    UPDATE crm_email_consent
    SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1
    WHERE team_id = team1 AND link_id = l_shared1;

    INSERT INTO crm_email_backfill_outbox
        (team_id, user_id, owner_kind, link_id, consent_incarnation, policy_version, work_id)
    VALUES (team1, shared_macro, 'shared', l_shared1, inc_s1, 1, work_s1);

    INSERT INTO crm_email_policy_work
        (team_id, user_id, owner_kind, work_id, link_id, consent_incarnation, policy_version)
    VALUES (team1, shared_macro, 'shared', work_s1, l_shared1, inc_s1, 1);

    INSERT INTO crm_email_policy_previews
        (team_id, user_id, owner_kind, preview_id, link_id, consent_incarnation, policy_version, context_id, definition, expires_at)
    VALUES (team1, shared_macro, 'shared', prev_s1, l_shared1, inc_s1, 1, ctx_s1, '{}'::jsonb, now() + interval '1 hour');

    INSERT INTO crm_email_policy_audit
        (team_id, user_id, owner_kind, actor_user_id, event_id, link_id, consent_incarnation, policy_version, action, actor_kind, next_revision)
    VALUES (team1, shared_macro, 'shared', u1, evt_s1, l_shared1, inc_s1, 1, 'rules_activated', 'member', 1);

    INSERT INTO crm_email_policy_idempotency
        (team_id, user_id, owner_kind, consent_incarnation, request_id, link_id, expected_policy_version, policy_version, request_hash, outcome)
    VALUES (team1, shared_macro, 'shared', inc_s1, req_s1, l_shared1, 0, 1, decode(repeat('ef', 32), 'hex'), '{"ok":true}'::jsonb);

    INSERT INTO crm_email_thread_exclusions (team_id, user_id, owner_kind, link_id, thread_id)
    VALUES (team1, shared_macro, 'shared', l_shared1, t_shared1);

    IF NOT EXISTS (
        SELECT 1 FROM crm_email_consent
        WHERE team_id = team1 AND link_id = l_shared1
          AND owner_kind = 'shared' AND member_user_id IS NULL AND shared_macro_id = shared_macro
    ) THEN
        RAISE EXCEPTION 'shared consent insert did not sync shared_macro_id';
    END IF;

    -- 7. Cascade A: DELETE FROM team_user removes member (even with active_rule_revision) but keeps shared rows
    DELETE FROM team_user WHERE team_id = team1 AND user_id = u1;
    IF EXISTS (SELECT 1 FROM crm_email_consent WHERE team_id = team1 AND user_id = u1)
       OR EXISTS (SELECT 1 FROM crm_email_backfill_outbox WHERE team_id = team1 AND user_id = u1)
       OR EXISTS (SELECT 1 FROM crm_email_policy_work WHERE team_id = team1 AND user_id = u1)
       OR EXISTS (SELECT 1 FROM crm_email_policy_previews WHERE team_id = team1 AND user_id = u1)
       OR EXISTS (SELECT 1 FROM crm_email_rule_revisions WHERE team_id = team1 AND user_id = u1)
       OR EXISTS (SELECT 1 FROM crm_email_policy_audit WHERE team_id = team1 AND user_id = u1)
       OR EXISTS (SELECT 1 FROM crm_email_policy_idempotency WHERE team_id = team1 AND user_id = u1)
       OR EXISTS (SELECT 1 FROM crm_email_thread_exclusions WHERE team_id = team1 AND user_id = u1) THEN
        RAISE EXCEPTION 'team_user DELETE did not cascade member rows across all 8 tables';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM crm_email_consent WHERE team_id = team1 AND link_id = l_shared1) THEN
        RAISE EXCEPTION 'team_user DELETE accidentally removed shared inbox consent';
    END IF;

    -- 8. Cascade B: DELETE FROM promoted_shared_mailboxes removes shared rows (with active_rule_revision) but keeps members
    DELETE FROM promoted_shared_mailboxes WHERE macro_id = shared_macro;
    IF EXISTS (SELECT 1 FROM crm_email_consent WHERE team_id = team1 AND user_id = shared_macro)
       OR EXISTS (SELECT 1 FROM crm_email_backfill_outbox WHERE team_id = team1 AND user_id = shared_macro)
       OR EXISTS (SELECT 1 FROM crm_email_policy_work WHERE team_id = team1 AND user_id = shared_macro)
       OR EXISTS (SELECT 1 FROM crm_email_policy_previews WHERE team_id = team1 AND user_id = shared_macro)
       OR EXISTS (SELECT 1 FROM crm_email_rule_revisions WHERE team_id = team1 AND user_id = shared_macro)
       OR EXISTS (SELECT 1 FROM crm_email_policy_audit WHERE team_id = team1 AND user_id = shared_macro)
       OR EXISTS (SELECT 1 FROM crm_email_policy_idempotency WHERE team_id = team1 AND user_id = shared_macro)
       OR EXISTS (SELECT 1 FROM crm_email_thread_exclusions WHERE team_id = team1 AND user_id = shared_macro) THEN
        RAISE EXCEPTION 'promoted_shared_mailboxes DELETE did not cascade shared rows across all 8 tables';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM crm_email_consent WHERE team_id = team1 AND user_id = u2) THEN
        RAISE EXCEPTION 'promoted_shared_mailboxes DELETE accidentally removed member rows';
    END IF;

    -- 9. Cascade C: DELETE FROM email_links cascades crm_email_backfill_outbox + crm_email_consent
    DELETE FROM email_links WHERE id = l2_pri;
    IF EXISTS (SELECT 1 FROM crm_email_consent WHERE team_id = team1 AND user_id = u2)
       OR EXISTS (SELECT 1 FROM crm_email_backfill_outbox WHERE team_id = team1 AND user_id = u2) THEN
        RAISE EXCEPTION 'email_links DELETE did not cascade consent and backfill outbox';
    END IF;

    -- 9b. Purging an old link after primary replacement or legacy upsert must NOT
    --     cascade-delete queued legacy outbox work whose consent points at a live link.
    INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES
        (l3_new, u3, 'fa_pri_3_new', 'user-0003@example.com', 'GMAIL'),
        (l3_temp, u3, 'fa_temp_3', 'temp-3@other.example.com', 'GMAIL');
    UPDATE crm_email_consent SET link_id = l3_new WHERE team_id = team1 AND user_id = u3;
    DELETE FROM email_links WHERE id = l3_pri;
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox
        WHERE team_id = team1 AND user_id = u3
          AND link_id IS NULL AND mailbox_link_id = l3_new
    ) THEN
        RAISE EXCEPTION 'purging replaced primary link deleted legacy outbox row while consent pointed at live l3_new';
    END IF;

    -- Modern -> legacy upsert while consent points at l3_new must also survive purging l3_temp.
    UPDATE crm_email_backfill_outbox
    SET link_id = l3_temp, consent_incarnation = inc_s1, policy_version = 1, work_id = work_s1
    WHERE team_id = team1 AND user_id = u3;
    INSERT INTO crm_email_backfill_outbox (team_id, user_id)
    VALUES (team1, u3)
    ON CONFLICT (team_id, user_id) DO UPDATE
    SET link_id = NULL, consent_incarnation = NULL, policy_version = NULL,
        work_id = NULL, requested_at = now();
    DELETE FROM email_links WHERE id = l3_temp;
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox
        WHERE team_id = team1 AND user_id = u3
          AND link_id IS NULL AND mailbox_link_id = l3_new
    ) THEN
        RAISE EXCEPTION 'post-FK legacy upsert failed to survive purge of old link l3_temp';
    END IF;

    -- 10. Cascade D: DELETE FROM team cascades BOTH member and shared rows (with active_rule_revision)
    INSERT INTO crm_email_rule_revisions (team_id, user_id, owner_kind, revision, link_id, schema_version, definition)
    VALUES (team2, shared_macro2, 'shared', 1, l_shared2, 1, '{}'::jsonb);
    INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, consent_incarnation)
    VALUES (team2, shared_macro2, 'shared', l_shared2, inc_s2);
    UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1
    WHERE team_id = team2 AND link_id = l_shared2;
    INSERT INTO crm_email_thread_exclusions (team_id, user_id, owner_kind, link_id, thread_id)
    VALUES (team2, shared_macro2, 'shared', l_shared2, t_shared2);

    DELETE FROM team WHERE id = team2;
    IF EXISTS (SELECT 1 FROM crm_email_consent WHERE team_id = team2)
       OR EXISTS (SELECT 1 FROM crm_email_rule_revisions WHERE team_id = team2)
       OR EXISTS (SELECT 1 FROM crm_email_thread_exclusions WHERE team_id = team2) THEN
        RAISE EXCEPTION 'team DELETE did not cascade both member and shared rows';
    END IF;
    -- u2_owner's team2 deletion must not affect team1 rows
    IF NOT EXISTS (SELECT 1 FROM crm_email_consent WHERE team_id = team1 AND user_id = u3) THEN
        RAISE EXCEPTION 'team2 DELETE affected team1 consent rows';
    END IF;
    -- Silence unused variable check
    PERFORM u2_owner;
END $$;
