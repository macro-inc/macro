-- Simulate currently deployed writers running AFTER 20261208123033 (foundation)
-- and BEFORE backfill / FK swap: none of these statements name owner_kind,
-- member_user_id, shared_macro_id, or mailbox_link_id.
DO $$
DECLARE
    team1 CONSTANT UUID := '11111111-1111-1111-1111-111111111111';
    u3 CONSTANT TEXT := 'macro|user-0003@example.com';
    u5 CONSTANT TEXT := 'macro|user-0005@example.com';
    u6 CONSTANT TEXT := 'macro|user-0006@example.com';
    l3_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000003';
    l5_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000005';
    l6_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000006';
    l6_old CONSTANT UUID := '00000000-0000-0000-0002-000000000006';
    inc6 CONSTANT UUID := '00000000-0000-0000-0004-000000000006';
    work6 CONSTANT UUID := '00000000-0000-0000-0005-000000000006';
    inc3 CONSTANT UUID := '00000000-0000-0000-0004-000000000003';
    work3 CONSTANT UUID := '00000000-0000-0000-0005-000000000003';
    prev3 CONSTANT UUID := '00000000-0000-0000-0006-000000000003';
    ctx3 CONSTANT UUID := '00000000-0000-0000-0006-000000000004';
    evt3 CONSTANT UUID := '00000000-0000-0000-0007-000000000003';
    req3 CONSTANT UUID := '00000000-0000-0000-0008-000000000003';
    t3_excl CONSTANT UUID := '00000000-0000-0000-0003-000000000033';
BEGIN
    -- Legacy consent upsert via ON CONFLICT (team_id, user_id)
    INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled)
    VALUES (team1, u3, l3_pri, TRUE)
    ON CONFLICT (team_id, user_id) DO UPDATE
    SET link_id = EXCLUDED.link_id, enabled = EXCLUDED.enabled, updated_at = now();

    -- Legacy outbox upsert omitting link_id and mailbox_link_id
    INSERT INTO crm_email_backfill_outbox (team_id, user_id)
    VALUES (team1, u3)
    ON CONFLICT (team_id, user_id) DO UPDATE
    SET requested_at = now();

    INSERT INTO crm_email_policy_work
        (team_id, user_id, work_id, link_id, consent_incarnation, policy_version)
    VALUES (team1, u3, work3, l3_pri, inc3, 0)
    ON CONFLICT (team_id, user_id) DO UPDATE SET work_id = EXCLUDED.work_id;

    INSERT INTO crm_email_policy_previews
        (team_id, user_id, preview_id, link_id, consent_incarnation, policy_version, context_id, definition, expires_at)
    VALUES (team1, u3, prev3, l3_pri, inc3, 0, ctx3, '{}'::jsonb, now() + interval '1 hour')
    ON CONFLICT (team_id, user_id) DO UPDATE SET preview_id = EXCLUDED.preview_id;

    INSERT INTO crm_email_rule_revisions (team_id, user_id, revision, link_id, schema_version, definition)
    VALUES (team1, u3, 1, l3_pri, 1, '{}'::jsonb);

    INSERT INTO crm_email_policy_audit
        (team_id, user_id, event_id, link_id, policy_version, action, actor_kind)
    VALUES (team1, u3, evt3, l3_pri, 0, 'all_mail_enabled', 'member');

    INSERT INTO crm_email_policy_idempotency
        (team_id, user_id, consent_incarnation, request_id, link_id, expected_policy_version, policy_version, request_hash, outcome)
    VALUES (team1, u3, inc3, req3, l3_pri, 0, 0, decode(repeat('cd', 32), 'hex'), '{}'::jsonb);

    INSERT INTO email_threads (id, link_id) VALUES (t3_excl, l3_pri);
    INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id)
    VALUES (team1, u3, l3_pri, t3_excl);

    -- Trigger must have populated owner scope and mailbox_link_id immediately
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_consent
        WHERE team_id = team1 AND user_id = u3
          AND owner_kind = 'member' AND member_user_id = u3 AND shared_macro_id IS NULL
    ) THEN
        RAISE EXCEPTION 'legacy consent insert did not sync owner scope';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox
        WHERE team_id = team1 AND user_id = u3
          AND owner_kind = 'member' AND member_user_id = u3 AND shared_macro_id IS NULL
          AND link_id IS NULL AND mailbox_link_id = l3_pri
    ) THEN
        RAISE EXCEPTION 'legacy outbox upsert did not sync owner scope and mailbox_link_id';
    END IF;

    -- Simulate a mailbox purge committing between foundation (123033) and the
    -- outbox FK migration (123957): enqueue a valid outbox row for u5, then
    -- purge l5_pri before the FK exists. 123957 must prune this dangling row
    -- under lock while keeping u1/u2/u3/u6 intact.
    INSERT INTO crm_email_backfill_outbox (team_id, user_id)
    VALUES (team1, u5);
    DELETE FROM email_links WHERE id = l5_pri;

    -- Legacy upsert clearing link_id on an existing outbox row pinned to l6_old
    -- while u6's consent still points at live primary l6_pri: the trigger must
    -- refresh mailbox_link_id to l6_pri so purging l6_old right before 123957
    -- leaves u6's legacy outbox work alive.
    INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
    VALUES (l6_old, u6, 'fa_old_6', 'old-6@other.example.com', 'GMAIL');
    INSERT INTO crm_email_backfill_outbox
        (team_id, user_id, link_id, consent_incarnation, policy_version, work_id)
    VALUES (team1, u6, l6_old, inc6, 1, work6);
    INSERT INTO crm_email_backfill_outbox (team_id, user_id)
    VALUES (team1, u6)
    ON CONFLICT (team_id, user_id) DO UPDATE
    SET link_id = NULL, consent_incarnation = NULL, policy_version = NULL,
        work_id = NULL, requested_at = now();
    IF NOT EXISTS (
        SELECT 1 FROM crm_email_backfill_outbox
        WHERE team_id = team1 AND user_id = u6
          AND link_id IS NULL AND mailbox_link_id = l6_pri
    ) THEN
        RAISE EXCEPTION 'legacy outbox upsert failed to repoint stale mailbox_link_id to live consent link';
    END IF;
    DELETE FROM email_links WHERE id = l6_old;
END $$;
