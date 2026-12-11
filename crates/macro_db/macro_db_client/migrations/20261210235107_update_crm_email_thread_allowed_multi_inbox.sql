SET LOCAL lock_timeout = '5s';

-- When multi-inbox enrollment is active, a member can hold more than one live
-- mailbox (including dual-provider GMAIL + OUTLOOK primaries). Never let the
-- legacy outbox re-homing trigger steal a pending outbox row whose
-- mailbox_link_id belongs to an actively consenting mailbox.
CREATE OR REPLACE FUNCTION public.crm_email_consent_sync_legacy_outbox_link()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
BEGIN
    IF NEW.owner_kind = 'member'
       AND NEW.enabled
       AND NEW.consent_incarnation IS NULL
       AND EXISTS (
           SELECT 1
           FROM email_links l
           WHERE l.id = NEW.link_id
             AND l.is_primary
             AND l.deleting_at IS NULL
             AND l.disconnect_requested_at IS NULL
             AND NOT l.needs_reauth
       ) THEN
        UPDATE crm_email_backfill_outbox o
        SET mailbox_link_id = NEW.link_id
        WHERE o.team_id = NEW.team_id
          AND o.member_user_id = NEW.user_id
          AND o.user_id = NEW.user_id
          AND o.owner_kind = 'member'
          AND o.link_id IS NULL
          AND o.mailbox_link_id IS DISTINCT FROM NEW.link_id
          AND NOT EXISTS (
              SELECT 1 FROM crm_email_consent active_slot
              WHERE active_slot.team_id = o.team_id
                AND active_slot.link_id = o.mailbox_link_id
                AND (active_slot.enabled OR active_slot.selected_enabled)
          )
          AND NOT EXISTS (
              SELECT 1 FROM crm_email_backfill_outbox existing
              WHERE existing.team_id = NEW.team_id
                AND existing.mailbox_link_id = NEW.link_id
          );
    END IF;
    RETURN NEW;
END;
$function$;

-- Personal/consumer email provider check mirroring
-- crm_core::generic_email_domains::is_personal_email_domain so direct thread
-- access checks can distinguish corporate mailbox domains from consumer mail
-- providers without pulling CRM domain crates into entity_access_outbound.
CREATE OR REPLACE FUNCTION public.crm_is_personal_email_domain(email_domain text)
RETURNS boolean
LANGUAGE sql
IMMUTABLE
PARALLEL SAFE
AS $function$
    SELECT regexp_replace(lower(btrim(COALESCE(email_domain, ''))), '^www\.', '') = ANY (ARRAY[
        'gmail.com', 'googlemail.com', 'outlook.com', 'outlook.co.uk', 'outlook.fr',
        'outlook.de', 'outlook.es', 'outlook.it', 'outlook.com.au', 'outlook.com.br',
        'outlook.in', 'outlook.jp', 'outlook.kr', 'outlook.cl', 'outlook.dk',
        'outlook.ie', 'outlook.my', 'outlook.ph', 'outlook.pt', 'outlook.sa',
        'outlook.sg', 'hotmail.com', 'hotmail.co.uk', 'hotmail.fr', 'hotmail.de',
        'hotmail.it', 'hotmail.es', 'hotmail.com.br', 'hotmail.com.ar', 'hotmail.com.mx',
        'hotmail.com.au', 'hotmail.be', 'hotmail.nl', 'hotmail.ca', 'hotmail.no',
        'hotmail.se', 'live.com', 'live.co.uk', 'live.fr', 'live.de',
        'live.it', 'live.com.au', 'live.ca', 'live.nl', 'live.se',
        'live.no', 'live.dk', 'live.fi', 'live.com.mx', 'msn.com',
        'passport.com', 'yahoo.com', 'ymail.com', 'rocketmail.com', 'yahoo.co.uk',
        'yahoo.fr', 'yahoo.de', 'yahoo.it', 'yahoo.es', 'yahoo.com.br',
        'yahoo.com.mx', 'yahoo.com.ar', 'yahoo.co.in', 'yahoo.co.jp', 'yahoo.com.au',
        'yahoo.ca', 'yahoo.com.sg', 'yahoo.com.hk', 'yahoo.com.tw', 'yahoo.com.ph',
        'yahoo.com.vn', 'yahoo.com.my', 'yahoo.no', 'yahoo.se', 'yahoo.dk',
        'yahoo.nl', 'yahoo.gr', 'yahoo.pt', 'icloud.com', 'me.com',
        'mac.com', 'aol.com', 'aim.com', 'att.net', 'bellsouth.net',
        'sbcglobal.net', 'ameritech.net', 'verizon.net', 'protonmail.com', 'proton.me',
        'pm.me', 'tutanota.com', 'tutanota.de', 'tutamail.com', 'tuta.io',
        'tuta.com', 'fastmail.com', 'fastmail.fm', 'hey.com', 'hushmail.com',
        'posteo.de', 'mailbox.org', 'runbox.com', 'countermail.com', 'startmail.com',
        'skiff.com', 'gmx.com', 'gmx.de', 'gmx.net', 'gmx.at',
        'gmx.ch', 'gmx.fr', 'gmx.es', 'gmx.us', 'web.de',
        't-online.de', 'freenet.de', 'yandex.com', 'yandex.ru', 'ya.ru',
        'mail.ru', 'list.ru', 'inbox.ru', 'bk.ru', 'rambler.ru',
        'ukr.net', 'qq.com', '163.com', '126.com', 'sina.com',
        'sina.cn', 'sohu.com', '139.com', 'aliyun.com', 'foxmail.com',
        '21cn.com', 'naver.com', 'daum.net', 'hanmail.net', 'nate.com',
        'ezweb.ne.jp', 'docomo.ne.jp', 'softbank.ne.jp', 'au.com', 'pchome.com.tw',
        'singnet.com.sg', 'rediffmail.com', 'indiatimes.com', 'uol.com.br', 'bol.com.br',
        'ig.com.br', 'terra.com.br', 'comcast.net', 'xfinity.com', 'cox.net',
        'charter.net', 'spectrum.net', 'earthlink.net', 'optonline.net', 'tmomail.net',
        'rogers.com', 'bell.net', 'sympatico.ca', 'btinternet.com', 'virginmedia.com',
        'orange.fr', 'wanadoo.fr', 'free.fr', 'laposte.net', 'libero.it',
        'alice.it', 'virgilio.it', 'telefonica.net', 'onet.pl', 'wp.pl',
        'o2.pl', 'interia.pl', 'seznam.cz', 'centrum.cz', 'mail.com',
        'email.com', 'zohomail.com', 'gawab.com', 'inbox.com', 'lavabit.com',
        'lycos.com', 'usa.com', 'consultant.com', 'engineer.com', 'cheerful.com',
        'dr.com', 'myself.com', 'linuxmail.org', 'iname.com', 'vivaldi.net'
    ]::text[])
$function$;

-- A thread exception covers the owner's other copies of the conversation:
-- with secondary mailboxes opted in, one conversation can reach several of
-- the owner's mailboxes, and the Team read would show whichever copy wasn't
-- excluded. Copies match by the Team read's dedupe key, the global_id of the
-- first message that isn't a draft.
CREATE OR REPLACE FUNCTION public.crm_email_thread_excluded(crm_team uuid, crm_user text, mailbox uuid, email_thread uuid)
RETURNS boolean
LANGUAGE sql
STABLE
AS $function$
    SELECT EXISTS (
        SELECT 1 FROM crm_email_thread_exclusions e
        WHERE e.team_id = crm_team AND e.user_id = crm_user
          AND e.thread_id = email_thread AND e.link_id = mailbox
    ) OR EXISTS (
        SELECT 1
        FROM (
            SELECT own.id
            FROM email_links own
            WHERE own.macro_id = crm_user AND own.id <> mailbox
            OFFSET 0
        ) own
        CROSS JOIN LATERAL (
            SELECT root.global_id
            FROM email_messages root
            WHERE root.thread_id = email_thread
              AND root.is_draft = FALSE AND root.global_id IS NOT NULL
            ORDER BY root.internal_date_ts, root.id
            LIMIT 1
        ) conversation
        CROSS JOIN LATERAL (
            SELECT m.thread_id
            FROM email_messages m
            WHERE m.link_id = own.id AND m.global_id = conversation.global_id
            OFFSET 0
        ) copy
        -- Probe the copy's exceptions by thread: a planner that pulls this
        -- check up reads every exception the owner holds on each call.
        WHERE EXISTS (
            SELECT 1
            FROM (
                SELECT e.team_id, e.user_id, e.link_id
                FROM crm_email_thread_exclusions e
                WHERE e.thread_id = copy.thread_id
                OFFSET 0
            ) e
            WHERE e.team_id = crm_team AND e.user_id = crm_user AND e.link_id = own.id
        )
          AND (
              SELECT root.global_id
              FROM email_messages root
              WHERE root.thread_id = copy.thread_id
                AND root.is_draft = FALSE AND root.global_id IS NOT NULL
              ORDER BY root.internal_date_ts, root.id
              LIMIT 1
          ) = conversation.global_id
    )
$function$;

-- Extend crm_email_thread_allowed to opted-in secondary member mailboxes and
-- enrolled promoted shared inboxes. Shared-inbox selected-rule target visibility
-- requires at least one live owner/admin team delegate in macro_user_links +
-- team_user rather than unconditionally elevating to admin.
CREATE OR REPLACE FUNCTION public.crm_email_thread_allowed(crm_team uuid, email_thread uuid)
RETURNS boolean
LANGUAGE sql
STABLE
AS $function$
    WITH policy AS MATERIALIZED (
        SELECT t.id AS thread_id, l.id AS link_id, l.macro_id AS user_id,
               consent.mode, consent.active_rule_revision,
               CASE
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
