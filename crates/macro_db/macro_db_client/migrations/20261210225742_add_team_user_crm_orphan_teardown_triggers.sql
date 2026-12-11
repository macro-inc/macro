-- Single-table trigger migration on team_user (ShareRowExclusiveLock only, no
-- DROP TRIGGER and no multi-table DDL lock cycles):
-- 1. BEFORE DELETE enqueues departing member links (both promoted former-secondary
--    member grants and owned personal links with consent or contact sources in the
--    team) into crm_email_teardown_queue before crm_email_consent_member_owner_fkey
--    cascade-deletes the member's consent row, inserting tokens only for surviving
--    email_links rows actually locked FOR KEY SHARE. In the same pass, in link
--    order, it takes the shared inboxes the member delegates (email_links FOR NO
--    KEY UPDATE, then their consent rows): it fires before
--    team_user_release_private_crm_records, which locks the member's private
--    records and the team's previews, and writers take a shared inbox's link
--    and consent before those.
-- 2. AFTER DELETE locks candidate shared-inbox email_links rows FOR NO KEY UPDATE
--    in ORDER BY id before checking remaining live team delegates in a fresh
--    statement snapshot, serializing against concurrent PgMailboxSync::remove
--    (FOR UPDATE) and concurrent team_user departures without Read Committed
--    write-skew or lost teardown queue entries.
SET LOCAL lock_timeout = '5s';

-- Collect all shared consent rows in crm_team where departing either
-- still holds a macro_user_links edge or just detached as the last team
-- delegate (`last_delegate_detached` at the current policy_version before
-- DELETE FROM team_user acquired the row lock), so both detach->depart and
-- depart->detach lock orderings enqueue orphan teardown without duplicating
-- withdrawal audit rows.
CREATE OR REPLACE FUNCTION public.crm_departing_delegate_shared_links(crm_team uuid, departing text)
RETURNS uuid[]
LANGUAGE sql
STABLE
AS $function$
    SELECT array_agg(c.link_id ORDER BY c.link_id)
      FROM crm_email_consent c
     WHERE c.team_id = crm_team
       AND c.owner_kind = 'shared'
       AND (
           EXISTS (
               SELECT 1 FROM macro_user_links mul
               WHERE mul.link_id = c.link_id
                 AND mul.child_macro_id = c.user_id
                 AND mul.primary_macro_id = departing
           )
           OR (
               NOT (c.enabled OR c.selected_enabled)
               AND COALESCE((
                   SELECT a.policy_version = c.policy_version
                      AND a.actor_user_id = departing
                      AND a.actor_kind = 'system'
                      AND a.action = 'withdrawn'
                      AND a.details->>'reason' = 'last_delegate_detached'
                     FROM crm_email_policy_audit a
                    WHERE a.team_id = crm_team
                      AND a.link_id = c.link_id
                    ORDER BY a.event_id DESC
                    LIMIT 1
               ), FALSE)
           )
       )
$function$;

CREATE OR REPLACE FUNCTION public.crm_enqueue_promoted_member_teardown_on_member_delete()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
DECLARE
    candidate_links uuid[];
    shared_links uuid[];
    locked_links uuid[] := '{}';
    candidate record;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM team WHERE id = OLD.team_id) THEN
        RETURN OLD;
    END IF;

    SELECT array_agg(u.link_id ORDER BY u.link_id)
      INTO candidate_links
      FROM (
          SELECT c.link_id
            FROM crm_email_consent c
           WHERE c.team_id = OLD.team_id
             AND c.member_user_id = OLD.user_id
             AND c.user_id = OLD.user_id
             AND c.owner_kind = 'member'
          UNION
          SELECT l.id AS link_id
            FROM (
                SELECT id
                  FROM email_links
                 WHERE macro_id = OLD.user_id
                OFFSET 0
            ) l
           WHERE EXISTS (
               SELECT 1
                 FROM crm_contact_sources s
                WHERE (s.team_id, s.link_id) >= (OLD.team_id, l.id)
                  AND (s.team_id, s.link_id) <= (OLD.team_id, l.id)
           )
      ) u;

    shared_links := crm_departing_delegate_shared_links(OLD.team_id, OLD.user_id);

    FOR candidate IN
        SELECT u.link_id, bool_or(u.shared) AS shared, bool_or(NOT u.shared) AS member
          FROM (
              SELECT m.link_id, FALSE FROM unnest(candidate_links) AS m(link_id)
              UNION ALL
              SELECT s.link_id, TRUE FROM unnest(shared_links) AS s(link_id)
          ) u(link_id, shared)
         GROUP BY u.link_id
         ORDER BY u.link_id
    LOOP
        IF candidate.shared THEN
            PERFORM 1 FROM email_links WHERE id = candidate.link_id FOR NO KEY UPDATE;
        ELSE
            PERFORM 1 FROM email_links WHERE id = candidate.link_id FOR KEY SHARE;
        END IF;
        IF FOUND AND candidate.member THEN
            locked_links := locked_links || candidate.link_id;
        END IF;
    END LOOP;

    PERFORM 1
      FROM crm_email_consent c
     WHERE c.team_id = OLD.team_id
       AND c.link_id = ANY(shared_links)
       AND c.owner_kind = 'shared'
     ORDER BY c.link_id
       FOR NO KEY UPDATE;

    IF cardinality(locked_links) > 0 THEN
        INSERT INTO crm_email_teardown_queue (team_id, link_id, token)
        SELECT OLD.team_id,
               u.link_id,
               nextval(pg_get_serial_sequence('public.crm_email_teardown_queue', 'token'))
          FROM unnest(locked_links) AS u(link_id)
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
    locked_links uuid[];
    orphaned_links uuid[];
BEGIN
    -- Skip during whole-team cascade deletion; team_id FK cascades clean up all CRM tables.
    IF NOT EXISTS (SELECT 1 FROM team WHERE id = OLD.team_id) THEN
        RETURN OLD;
    END IF;

    candidate_links := crm_departing_delegate_shared_links(OLD.team_id, OLD.user_id);

    IF candidate_links IS NULL THEN
        RETURN OLD;
    END IF;

    -- Preserve canonical team_user -> email_links (ORDER BY id) -> consent lock
    -- order. FOR NO KEY UPDATE serializes against PgMailboxSync::remove (FOR UPDATE),
    -- concurrent team_user deletions (FOR NO KEY UPDATE), and re-enrollment (FOR SHARE)
    -- without blocking FOR KEY SHARE message/thread sync FKs.
    SELECT array_agg(locked.id ORDER BY locked.id)
      INTO locked_links
      FROM (
          SELECT l.id
            FROM email_links l
           WHERE l.id = ANY(candidate_links)
           ORDER BY l.id
             FOR NO KEY UPDATE
      ) locked;

    IF locked_links IS NULL THEN
        RETURN OLD;
    END IF;

    -- Fresh statement snapshot after acquiring the mailbox lock: determine which
    -- locked shared links now have zero live delegates remaining in OLD.team_id.
    SELECT array_agg(c.link_id ORDER BY c.link_id)
      INTO orphaned_links
      FROM crm_email_consent c
     WHERE c.team_id = OLD.team_id
       AND c.link_id = ANY(locked_links)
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
