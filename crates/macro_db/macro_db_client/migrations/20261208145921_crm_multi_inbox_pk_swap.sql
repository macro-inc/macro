-- Swap the four CRM email consent/policy/outbox primary keys from
-- (team_id, user_id) to (team_id, link_id) / (team_id, mailbox_link_id) using
-- the unique indexes created by 20261208123033_crm_multi_inbox_schema_foundation,
-- tighten consent incarnation ownership immutability, and update
-- crm_email_thread_allowed for opted-in secondary and promoted shared inboxes.
--
-- Requires the Step 2a writer cutover to be deployed first so no running pod
-- targets ON CONFLICT (team_id, user_id).

SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '30s';

-- Lock all four tiny CRM email tables without waiting before swapping their
-- primary keys. Step 2a's stop_sharing (consent -> outbox) and outbox worker
-- (outbox -> consent) lock these tables in opposite directions; NOWAIT avoids
-- forming a deadlock cycle and lets the migrator retry cleanly on contention.
LOCK TABLE crm_email_backfill_outbox,
           crm_email_consent,
           crm_email_policy_work,
           crm_email_policy_previews
    IN ACCESS EXCLUSIVE MODE NOWAIT;

ALTER TABLE crm_email_backfill_outbox
    DROP CONSTRAINT crm_email_backfill_outbox_pkey,
    ADD CONSTRAINT crm_email_backfill_outbox_pkey
        PRIMARY KEY USING INDEX crm_email_backfill_outbox_team_link_uidx;

ALTER TABLE crm_email_consent
    DROP CONSTRAINT crm_email_consent_pkey,
    ADD CONSTRAINT crm_email_consent_pkey
        PRIMARY KEY USING INDEX crm_email_consent_team_link_uidx,
    ADD COLUMN orphan_teardown_pending BOOLEAN NOT NULL DEFAULT FALSE,
    ADD CONSTRAINT crm_email_consent_orphan_teardown_shared_only
        CHECK (NOT orphan_teardown_pending OR owner_kind = 'shared');

-- Supports retryable team-departure teardown of orphaned shared inboxes even
-- after consent is revoked or a delegate detaches before the worker runs.
CREATE INDEX crm_email_consent_team_shared_teardown_idx
    ON crm_email_consent (team_id, link_id)
    WHERE owner_kind = 'shared' AND orphan_teardown_pending;

-- Backs (user_id, link_id) keyset paging of team policy source events so
-- Step 2a and Step 2b workers remain cursor-compatible during flag-off rollout.
CREATE INDEX crm_email_consent_team_user_link_idx
    ON crm_email_consent (team_id, user_id, link_id);

ALTER TABLE crm_email_policy_work
    DROP CONSTRAINT crm_email_policy_work_pkey,
    ADD CONSTRAINT crm_email_policy_work_pkey
        PRIMARY KEY USING INDEX crm_email_policy_work_team_link_uidx;

ALTER TABLE crm_email_policy_previews
    DROP CONSTRAINT crm_email_policy_previews_pkey,
    ADD CONSTRAINT crm_email_policy_previews_pkey
        PRIMARY KEY USING INDEX crm_email_policy_previews_team_link_uidx;

CREATE OR REPLACE FUNCTION public.crm_guard_email_consent_incarnation()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
BEGIN
    IF TG_OP = 'INSERT' THEN
        -- Modern initialization is a disabled row, never an implicit grant.
        IF NEW.enabled OR NEW.selected_enabled OR NEW.mode <> 'all'
           OR NEW.active_rule_revision IS NOT NULL OR NEW.policy_version <> 0 THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Initialize contribution identity before granting consent';
        END IF;
    ELSE
        IF (NEW.team_id, NEW.user_id, NEW.owner_kind)
           IS DISTINCT FROM (OLD.team_id, OLD.user_id, OLD.owner_kind) THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Contribution ownership is immutable';
        END IF;
        -- Note: NEW.link_id immutability is deferred to post-Step-2b cleanup so
        -- deployed Step 2a writers' single-primary replacement UPDATE stays
        -- compatible during the flag-off rolling deploy. Rollback floor: once
        -- enable-crm-multi-inbox has allowed secondary consent rows to be
        -- created, rollback requires a mailbox-aware binary (disabling the flag
        -- blocks new multi-inbox writes without removing existing secondary rows,
        -- which would violate Step 2a's scalar (team_id, user_id) observer query).
        IF OLD.consent_incarnation IS NOT NULL
           AND NEW.consent_incarnation IS DISTINCT FROM OLD.consent_incarnation THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Contribution incarnation is immutable';
        END IF;
        IF OLD.consent_incarnation IS NULL AND NEW.consent_incarnation IS NOT NULL
           AND (NEW.link_id, NEW.mode, NEW.enabled, NEW.selected_enabled,
                NEW.active_rule_revision, NEW.policy_version)
               IS DISTINCT FROM
               (OLD.link_id, OLD.mode, OLD.enabled, OLD.selected_enabled,
                OLD.active_rule_revision, OLD.policy_version) THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Initialize contribution identity without changing consent';
        END IF;
    END IF;
    RETURN NEW;
END;
$function$;

DROP TRIGGER crm_email_consent_15_incarnation_update ON crm_email_consent;
CREATE TRIGGER crm_email_consent_15_incarnation_update
    BEFORE UPDATE OF team_id, user_id, owner_kind, consent_incarnation
    ON crm_email_consent
    FOR EACH ROW
    EXECUTE FUNCTION crm_guard_email_consent_incarnation();

CREATE OR REPLACE FUNCTION public.crm_email_thread_allowed(crm_team uuid, email_thread uuid)
RETURNS boolean
LANGUAGE sql
STABLE
AS $function$
    WITH policy AS MATERIALIZED (
        SELECT t.id AS thread_id, l.id AS link_id, l.macro_id AS user_id,
               consent.mode, consent.active_rule_revision,
               CASE
                   WHEN consent.owner_kind = 'shared' THEN 'admin'::team_role
                   ELSE member.team_role
               END AS team_role
        FROM email_threads t
        JOIN email_links l ON l.id = t.link_id AND l.deleting_at IS NULL
        JOIN crm_email_consent consent
          ON consent.team_id = crm_team AND consent.link_id = l.id
         AND consent.user_id = l.macro_id AND (consent.enabled OR consent.selected_enabled)
        LEFT JOIN team_user member
          ON consent.owner_kind = 'member'
         AND member.team_id = crm_team AND member.user_id = l.macro_id
        WHERE t.id = email_thread
          AND (
              (consent.owner_kind = 'member' AND member.user_id IS NOT NULL)
              OR (
                  consent.owner_kind = 'shared'
                  AND EXISTS (
                      SELECT 1 FROM promoted_shared_mailboxes p
                      WHERE p.macro_id = l.macro_id
                  )
                  AND EXISTS (
                      SELECT 1
                      FROM (
                          SELECT primary_macro_id
                          FROM macro_user_links
                          WHERE link_id = l.id AND child_macro_id = l.macro_id
                          OFFSET 0
                      ) mul
                      JOIN LATERAL (
                          SELECT 1
                          FROM team_user tu
                          WHERE tu.user_id = mul.primary_macro_id
                            AND tu.team_id = crm_team
                          OFFSET 0
                      ) tu ON TRUE
                  )
              )
          )
          AND NOT crm_email_thread_excluded(crm_team, l.macro_id, l.id, t.id)
    ), participants AS MATERIALIZED (
        SELECT lower(ec.email_address) AS address,
               lower(split_part(ec.email_address, '@', 2)) AS domain
        FROM policy p
        JOIN email_messages m ON m.thread_id = p.thread_id AND NOT m.is_draft
        JOIN email_contacts ec ON ec.id = m.from_contact_id
        UNION
        SELECT lower(ec.email_address), lower(split_part(ec.email_address, '@', 2))
        FROM policy p
        JOIN email_messages m ON m.thread_id = p.thread_id AND NOT m.is_draft
        JOIN email_message_recipients r ON r.message_id = m.id
        JOIN email_contacts ec ON ec.id = r.contact_id
    ), contact_targets AS MATERIALIZED (
        -- Resolve at most the policy's contact IDs, not every address held
        -- by those contacts. Participant probes use (contact_id, email).
        SELECT ct.id
        FROM policy p
        CROSS JOIN LATERAL (
            SELECT contact_id FROM crm_email_rule_contacts
            WHERE team_id = crm_team AND user_id = p.user_id
              AND revision = p.active_rule_revision OFFSET 0
        ) r
        CROSS JOIN LATERAL (
            SELECT id, team_id, company_id, hidden FROM crm_contacts
            WHERE id = r.contact_id OFFSET 0
        ) ct
        LEFT JOIN LATERAL (
            SELECT team_id, hidden FROM crm_companies
            WHERE id = ct.company_id OFFSET 0
        ) co ON TRUE
        WHERE p.mode = 'selected' AND ct.team_id = crm_team
          AND (NOT ct.hidden OR p.team_role <> 'member')
          AND (ct.company_id IS NULL OR
               (co.team_id = crm_team AND (NOT co.hidden OR p.team_role <> 'member')))
    ), company_targets AS MATERIALIZED (
        SELECT co.id
        FROM policy p
        CROSS JOIN LATERAL (
            SELECT company_id FROM crm_email_rule_companies
            WHERE team_id = crm_team AND user_id = p.user_id
              AND revision = p.active_rule_revision OFFSET 0
        ) r
        CROSS JOIN LATERAL (
            SELECT id, team_id, hidden FROM crm_companies
            WHERE id = r.company_id OFFSET 0
        ) co
        WHERE p.mode = 'selected' AND co.team_id = crm_team
          AND (NOT co.hidden OR p.team_role <> 'member')
    )
    SELECT EXISTS (
        SELECT 1 FROM policy p
        WHERE EXISTS (
            SELECT 1 FROM email_messages m
            WHERE m.thread_id = p.thread_id AND NOT m.is_draft
        )
          AND (
              p.mode = 'all'
              OR EXISTS (
                  SELECT 1 FROM crm_email_rule_threads r
                  WHERE r.team_id = crm_team AND r.user_id = p.user_id
                    AND r.revision = p.active_rule_revision AND r.thread_id = p.thread_id
              )
              OR EXISTS (
                  SELECT 1 FROM participants participant
                  WHERE EXISTS (
                      SELECT 1 FROM crm_email_rule_addresses r
                      WHERE r.team_id = crm_team AND r.user_id = p.user_id
                        AND r.revision = p.active_rule_revision AND r.address = participant.address
                  )
                     OR EXISTS (
                         SELECT 1 FROM contact_targets target
                         CROSS JOIN LATERAL (
                             SELECT 1 FROM crm_contact_emails ce
                             -- Equal row bounds keep this a composite-key
                             -- probe; the global email index can fan out
                             -- across unrelated teams with the same address.
                             WHERE (ce.contact_id, ce.email)
                                   BETWEEN (target.id, participant.address)
                                       AND (target.id, participant.address)
                             OFFSET 0
                         ) matched
                     )
                     OR EXISTS (
                         SELECT 1 FROM (
                             SELECT participant.domain AS suffix
                             UNION ALL
                             SELECT substr(participant.domain, dot + 1)
                             FROM generate_series(1, length(participant.domain)) dot
                             WHERE substr(participant.domain, dot, 1) = '.'
                         ) suffix
                         WHERE EXISTS (
                             SELECT 1 FROM crm_email_rule_domains r
                             WHERE r.team_id = crm_team AND r.user_id = p.user_id
                               AND r.revision = p.active_rule_revision AND r.domain = suffix.suffix
                         )
                            OR EXISTS (
                                SELECT 1 FROM crm_domains d
                                WHERE d.team_id = crm_team AND lower(d.domain) = suffix.suffix
                                  AND d.company_id = ANY(ARRAY(SELECT id FROM company_targets))
                            )
                     )
              )
          )
          AND NOT EXISTS (
              SELECT 1 FROM participants participant
              WHERE crm_email_domain_blocked(crm_team, p.user_id, participant.domain)
          )
    )
$function$;

-- Atomically revoke an enrolled promoted shared inbox's CRM consent inside the
-- team_user deletion transaction whenever the departing member was its last
-- live delegate in that team, and mark orphan_teardown_pending = TRUE so the
-- async team-departure worker can tear down records even if the enqueue fails,
-- the user detaches before the worker runs, or a teardown attempt retries.
CREATE OR REPLACE FUNCTION public.crm_revoke_orphaned_shared_consent_on_member_delete()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
DECLARE
    candidate_links uuid[];
BEGIN
    -- Skip during whole-team cascade deletion; team_id FK cascades clean up all CRM tables.
    IF NOT EXISTS (SELECT 1 FROM team WHERE id = OLD.team_id) THEN
        RETURN OLD;
    END IF;

    -- Fast path: 0 rows for teams without an active enrolled shared inbox delegated by OLD.user_id.
    SELECT array_agg(c.link_id ORDER BY c.link_id)
      INTO candidate_links
      FROM crm_email_consent c
     WHERE c.team_id = OLD.team_id
       AND c.owner_kind = 'shared'
       AND (c.enabled OR c.selected_enabled)
       AND EXISTS (
           SELECT 1 FROM macro_user_links mul
           WHERE mul.link_id = c.link_id
             AND mul.child_macro_id = c.user_id
             AND mul.primary_macro_id = OLD.user_id
       )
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

    IF candidate_links IS NULL THEN
        RETURN OLD;
    END IF;

    -- Preserve global team_user -> email_links -> crm_email_consent lock order before
    -- updating consent and inserting into crm_email_policy_audit (FK -> email_links).
    PERFORM 1
      FROM email_links l
     WHERE l.id = ANY(candidate_links)
     ORDER BY l.id
       FOR KEY SHARE;

    WITH orphaned AS (
        UPDATE crm_email_consent c
           SET enabled = FALSE,
               selected_enabled = FALSE,
               orphan_teardown_pending = TRUE,
               updated_at = now()
         WHERE c.team_id = OLD.team_id
           AND c.link_id = ANY(candidate_links)
           AND c.owner_kind = 'shared'
           AND (c.enabled OR c.selected_enabled)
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
           )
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
          SELECT overlay(
              uuid_send(gen_random_uuid())
              placing decode(
                  lpad(to_hex((extract(epoch FROM clock_timestamp()) * 1000)::bigint), 12, '0'),
                  'hex'
              )
              FROM 1 FOR 6
          ) AS bytes
      ) r;

    RETURN OLD;
END;
$function$;

DROP TRIGGER IF EXISTS team_user_revoke_orphaned_shared_crm_consent ON team_user;
CREATE TRIGGER team_user_revoke_orphaned_shared_crm_consent
    AFTER DELETE ON team_user
    FOR EACH ROW
    EXECUTE FUNCTION crm_revoke_orphaned_shared_consent_on_member_delete();
