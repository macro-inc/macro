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

-- Lock order matches outbox.rs (crm_email_backfill_outbox before crm_email_consent).
ALTER TABLE crm_email_backfill_outbox
    DROP CONSTRAINT crm_email_backfill_outbox_pkey,
    ADD CONSTRAINT crm_email_backfill_outbox_pkey
        PRIMARY KEY USING INDEX crm_email_backfill_outbox_team_link_uidx;

ALTER TABLE crm_email_consent
    DROP CONSTRAINT crm_email_consent_pkey,
    ADD CONSTRAINT crm_email_consent_pkey
        PRIMARY KEY USING INDEX crm_email_consent_team_link_uidx;

ALTER TABLE crm_email_policy_work
    DROP CONSTRAINT crm_email_policy_work_pkey,
    ADD CONSTRAINT crm_email_policy_work_pkey
        PRIMARY KEY USING INDEX crm_email_policy_work_team_link_uidx;

ALTER TABLE crm_email_policy_previews
    DROP CONSTRAINT crm_email_policy_previews_pkey,
    ADD CONSTRAINT crm_email_policy_previews_pkey
        PRIMARY KEY USING INDEX crm_email_policy_previews_team_link_uidx;

-- Partial index for active promoted shared inboxes per team so shared-inbox
-- reads, domain guards, discovery, and orphan checks never walk all consent rows.
CREATE INDEX crm_email_consent_team_shared_active_idx
    ON crm_email_consent (team_id, link_id)
    WHERE owner_kind = 'shared' AND (enabled OR selected_enabled);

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
        -- compatible during rolling deploy and rollback.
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
