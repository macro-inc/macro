-- Single-table trigger migration on team_user (ShareRowExclusiveLock only, no
-- DROP TRIGGER and no multi-table DDL lock cycles):
-- 1. BEFORE DELETE enqueues promoted former-secondary member links
--    (owner_kind = 'member' where email_links.macro_id <> OLD.user_id) into
--    crm_email_teardown_queue before crm_email_consent_member_owner_fkey
--    cascade-deletes the member's consent row.
-- 2. AFTER DELETE locks candidate shared-inbox email_links rows FOR NO KEY UPDATE
--    in ORDER BY id before checking remaining live team delegates in a fresh
--    statement snapshot, serializing against concurrent PgMailboxSync::remove
--    (FOR UPDATE) and concurrent team_user departures without Read Committed
--    write-skew or lost teardown queue entries.
SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE FUNCTION public.crm_enqueue_promoted_member_teardown_on_member_delete()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
DECLARE
    promoted_links uuid[];
BEGIN
    IF NOT EXISTS (SELECT 1 FROM team WHERE id = OLD.team_id) THEN
        RETURN OLD;
    END IF;

    SELECT array_agg(c.link_id ORDER BY c.link_id)
      INTO promoted_links
      FROM crm_email_consent c
      CROSS JOIN LATERAL (
          SELECT macro_id
          FROM email_links
          WHERE id = c.link_id
          OFFSET 0
      ) l
     WHERE c.team_id = OLD.team_id
       AND c.member_user_id = OLD.user_id
       AND c.user_id = OLD.user_id
       AND c.owner_kind = 'member'
       AND l.macro_id <> OLD.user_id;

    IF promoted_links IS NOT NULL THEN
        PERFORM 1
          FROM email_links l
         WHERE l.id = ANY(promoted_links)
         ORDER BY l.id
           FOR KEY SHARE;

        INSERT INTO crm_email_teardown_queue (team_id, link_id, token)
        SELECT OLD.team_id,
               u.link_id,
               nextval(pg_get_serial_sequence('public.crm_email_teardown_queue', 'token'))
          FROM unnest(promoted_links) AS u(link_id)
        ON CONFLICT (team_id, link_id) DO UPDATE
            SET token = EXCLUDED.token,
                created_at = now();
    END IF;

    RETURN OLD;
END;
$function$;

CREATE TRIGGER team_user_05_enqueue_promoted_member_crm_teardown
    BEFORE DELETE ON team_user
    FOR EACH ROW
    EXECUTE FUNCTION crm_enqueue_promoted_member_teardown_on_member_delete();

CREATE OR REPLACE FUNCTION public.crm_revoke_orphaned_shared_consent_on_member_delete()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
DECLARE
    candidate_links uuid[];
    orphaned_links uuid[];
BEGIN
    -- Skip during whole-team cascade deletion; team_id FK cascades clean up all CRM tables.
    IF NOT EXISTS (SELECT 1 FROM team WHERE id = OLD.team_id) THEN
        RETURN OLD;
    END IF;

    -- Collect all shared consent rows in OLD.team_id where OLD.user_id currently
    -- holds a macro_user_links edge, without pre-filtering by enabled or
    -- remaining delegates so concurrent detach/departure serializes on email_links.
    SELECT array_agg(c.link_id ORDER BY c.link_id)
      INTO candidate_links
      FROM crm_email_consent c
     WHERE c.team_id = OLD.team_id
       AND c.owner_kind = 'shared'
       AND EXISTS (
           SELECT 1 FROM macro_user_links mul
           WHERE mul.link_id = c.link_id
             AND mul.child_macro_id = c.user_id
             AND mul.primary_macro_id = OLD.user_id
       );

    IF candidate_links IS NULL THEN
        RETURN OLD;
    END IF;

    -- Preserve canonical team_user -> email_links (ORDER BY id) -> consent lock
    -- order. FOR NO KEY UPDATE serializes against PgMailboxSync::remove (FOR UPDATE),
    -- concurrent team_user deletions (FOR NO KEY UPDATE), and re-enrollment (FOR SHARE)
    -- without blocking FOR KEY SHARE message/thread sync FKs.
    PERFORM 1
      FROM email_links l
     WHERE l.id = ANY(candidate_links)
     ORDER BY l.id
       FOR NO KEY UPDATE;

    -- Fresh statement snapshot after acquiring the mailbox lock: determine which
    -- candidate shared links now have zero live delegates remaining in OLD.team_id.
    SELECT array_agg(c.link_id ORDER BY c.link_id)
      INTO orphaned_links
      FROM crm_email_consent c
     WHERE c.team_id = OLD.team_id
       AND c.link_id = ANY(candidate_links)
       AND c.owner_kind = 'shared'
       AND NOT EXISTS (
           SELECT 1
           FROM (
               SELECT primary_macro_id
               FROM macro_user_links
               WHERE link_id = c.link_id AND child_macro_id = c.user_id
               OFFSET 0
           ) mul
           JOIN LATERAL (
               SELECT 1
               FROM team_user tu
               WHERE tu.user_id = mul.primary_macro_id AND tu.team_id = OLD.team_id
               OFFSET 0
           ) tu ON TRUE
       );

    IF orphaned_links IS NULL THEN
        RETURN OLD;
    END IF;

    -- Always enqueue teardown with a fresh per-revocation token, even if a
    -- concurrent detach disabled consent moments before committing.
    INSERT INTO crm_email_teardown_queue (team_id, link_id, token)
    SELECT OLD.team_id,
           u.link_id,
           nextval(pg_get_serial_sequence('public.crm_email_teardown_queue', 'token'))
      FROM unnest(orphaned_links) AS u(link_id)
    ON CONFLICT (team_id, link_id) DO UPDATE
        SET token = EXCLUDED.token,
            created_at = now();

    WITH orphaned AS (
        UPDATE crm_email_consent c
           SET enabled = FALSE,
               selected_enabled = FALSE,
               updated_at = now()
         WHERE c.team_id = OLD.team_id
           AND c.link_id = ANY(orphaned_links)
           AND c.owner_kind = 'shared'
           AND (c.enabled OR c.selected_enabled)
        RETURNING c.team_id, c.user_id, c.link_id, c.consent_incarnation,
                  c.policy_version, c.mode, c.active_rule_revision
    )
    INSERT INTO crm_email_policy_audit (
        team_id, user_id, owner_kind, event_id, link_id,
        consent_incarnation, policy_version, action, actor_kind,
        actor_user_id, previous_revision, next_revision, details
    )
    SELECT o.team_id, o.user_id, 'shared',
           encode(
               set_byte(
                   set_byte(r.bytes, 6, (get_byte(r.bytes, 6) & 15) | 112),
                   8, (get_byte(r.bytes, 8) & 63) | 128
               ),
               'hex'
           )::uuid,
           o.link_id, o.consent_incarnation, o.policy_version,
           'withdrawn', 'system', OLD.user_id,
           o.active_rule_revision, o.active_rule_revision,
           jsonb_build_object('mode', o.mode, 'enabled', false, 'reason', 'no_team_delegates')
      FROM orphaned o
      CROSS JOIN LATERAL (
          SELECT decode(
              lpad(to_hex((extract(epoch FROM clock_timestamp()) * 1000)::bigint), 12, '0')
              || substr(
                  md5(
                      clock_timestamp()::text
                      || txid_current()::text
                      || pg_backend_pid()::text
                      || random()::text
                      || o.link_id::text
                  ),
                  1,
                  20
              ),
              'hex'
          ) AS bytes
      ) r;

    RETURN OLD;
END;
$function$;

CREATE TRIGGER team_user_20_revoke_orphaned_shared_crm_consent
    AFTER DELETE ON team_user
    FOR EACH ROW
    EXECUTE FUNCTION crm_revoke_orphaned_shared_consent_on_member_delete();
