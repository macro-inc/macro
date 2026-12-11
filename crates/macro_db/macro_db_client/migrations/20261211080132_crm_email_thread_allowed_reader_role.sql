SET LOCAL lock_timeout = '5s';

-- crm_email_thread_allowed for one reader. Only the role each mailbox's
-- hidden-target check uses changes with the reader.
CREATE FUNCTION public.crm_email_thread_allowed(crm_team uuid, email_thread uuid, reader_role team_role)
RETURNS boolean
LANGUAGE sql
STABLE
AS $function$
    WITH policy AS MATERIALIZED (
        SELECT t.id AS thread_id, l.id AS link_id, l.macro_id AS user_id,
               consent.mode, consent.active_rule_revision,
               -- A hidden record a selected rule names admits mail for readers
               -- who may see hidden records: the team's admins and owner, when
               -- the mailbox itself may (a member's own role, or a shared
               -- inbox with an admin delegate). Any other reader is a member.
               CASE
                   WHEN reader_role IS DISTINCT FROM 'owner'
                        AND reader_role IS DISTINCT FROM 'admin' THEN 'member'::team_role
                   WHEN consent.owner_kind = 'shared' THEN
                       CASE
                           WHEN EXISTS (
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
                                       AND tu.team_role IN ('owner', 'admin')
                                   OFFSET 0
                               ) tu ON TRUE
                           ) THEN 'admin'::team_role
                           ELSE 'member'::team_role
                       END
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
          -- A system rule (Macro's sign-in mail) withholds the thread from
          -- every team read.
          AND t.hidden_reason IS NULL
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
          -- Avoid initializing the participant helper for each candidate on
          -- teams with no private records, even though it also checks the gate.
          AND CASE WHEN crm_email_team_has_private_records(crm_team)
                   THEN NOT crm_email_thread_private(crm_team, t.id)
                   ELSE TRUE END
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

-- The admin's view, for checks that have no reader: the interactions scan,
-- previews and the migration tests.
CREATE OR REPLACE FUNCTION public.crm_email_thread_allowed(crm_team uuid, email_thread uuid)
RETURNS boolean
LANGUAGE sql
STABLE
AS $function$
    SELECT public.crm_email_thread_allowed(crm_team, email_thread, 'admin'::team_role)
$function$;
