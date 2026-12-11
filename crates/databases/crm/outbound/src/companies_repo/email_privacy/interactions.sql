-- Set-based equivalent of filtering thread_interactions by
-- crm_email_thread_allowed($1, thread_id), returning the earliest (sent-first)
-- and latest eligible interaction messages and their witnesses.
--
-- Keep these predicates in sync with crm_email_thread_allowed,
-- crm_email_thread_private and crm_email_domain_blocked; the privacy parity
-- tests compare this query against those functions. Mail the provider no
-- longer has (`provider_missing`: deleted at Outlook) is no interaction, as a
-- Gmail deletion removes the row.
--
-- Cost structure:
-- 1. Resolve consent and per-source block state once; short-circuit before
--    touching message history if consent is absent, the target's own domain
--    is blocked, the target is private, or a `selected` mailbox has no
--    active rules.
-- 2. Sent messages: probe idx_email_message_recipients_contact_id_message_id
--    up to 201 rows. Small contacts (<= 200 recipient rows) resolve those rows
--    directly via email_messages_pkey; larger contacts (201..500k+ rows)
--    intersect idx_email_messages_link_id_sent_date and
--    idx_email_message_recipients_contact_id_message_id in a single GROUP BY
--    pass (zero heap fetches on either table on vacuumed pages; PostgreSQL
--    executes this as HashAggregate spilling cleanly above work_mem or
--    Sort+GroupAggregate, never an unspilled HashSetOp, Nested Loop, or
--    unhashed SubPlan), resolving email_messages_pkey lazily in timestamp
--    order for the first 32 rows and deduplicating sent mail by thread_id only
--    if all 32 are ineligible.
-- 3. Received messages: stream lazily in timestamp order via
--    idx_email_messages_from_contact_received_occurred (ASC only after sent
--    history yields no eligible message; DESC bounded by >= last_sent_at),
--    capped at 32 rows per contact before falling back to DISTINCT ON
--    (thread_id) deduplication, and resolving exact timestamp ties
--    deterministically.
-- 4. All stages share ONE per-thread eligibility predicate inside
--    `resolved_ends`, including the private-record veto, which matches the
--    thread's participants against private records resolved once per scan.
WITH RECURSIVE contributing_mailboxes AS MATERIALIZED (
    -- Resolve the mailbox first; stale statistics must not scan team_user or
    -- crm_email_consent across other teams.
    SELECT consent.team_id, consent.owner_kind, l.id AS link_id, l.macro_id AS owner,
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
                                 AND tu.team_id = $1
                                 AND tu.team_role IN ('owner', 'admin')
                               OFFSET 0
                           ) tu ON TRUE
                       ) THEN 'admin'::team_role
                       ELSE 'member'::team_role
                   END
               ELSE member.team_role
           END AS team_role,
           EXISTS (
               SELECT 1 FROM crm_personal_email_blocklist b
               WHERE b.team_id = $1 AND b.user_id = l.macro_id
           ) AS has_personal_blocks,
           EXISTS (
               SELECT 1 FROM crm_blocked_domains b
               WHERE b.team_id = $1
           ) AS has_team_blocks,
           EXISTS (
               -- ORDER BY c.id LIMIT 1 keeps crm_companies_disabled_email_team_idx
               -- chosen over crm_companies_team_id_idx even under stale statistics.
               SELECT 1 FROM (
                   SELECT c.id FROM crm_companies c
                   WHERE c.team_id = $1 AND NOT c.email_sync
                   ORDER BY c.id
                   LIMIT 1
               ) c
           ) AS has_company_blocks,
           -- The owner excluded a thread in another of their mailboxes, so a
           -- copy of that conversation here is excluded too.
           EXISTS (
               SELECT 1 FROM email_links own
               WHERE own.macro_id = l.macro_id AND own.id <> l.id
                 AND EXISTS (
                     SELECT 1 FROM crm_email_thread_exclusions e
                     WHERE e.link_id = own.id AND e.team_id = $1 AND e.user_id = l.macro_id
                 )
           ) AS excludes_elsewhere,
           -- This shares the statement snapshot and the population writer's privacy
           -- lock. Private authoring stays disabled until its history cost is bounded.
           crm_email_team_has_private_records($1) AS has_private
    FROM (
        SELECT id, macro_id FROM email_links
        WHERE id = $2 AND deleting_at IS NULL
        OFFSET 0
    ) l
    JOIN LATERAL (
        SELECT team_id, owner_kind, mode, active_rule_revision
        FROM crm_email_consent
        WHERE team_id = $1 AND user_id = l.macro_id AND link_id = l.id
          AND (enabled OR selected_enabled)
        OFFSET 0
    ) consent ON TRUE
    LEFT JOIN LATERAL (
        SELECT team_role FROM team_user
        WHERE consent.owner_kind = 'member' AND user_id = l.macro_id AND team_id = $1
        OFFSET 0
    ) member ON TRUE
    WHERE (
          (consent.owner_kind = 'member' AND member.team_role IS NOT NULL)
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
                      WHERE tu.user_id = mul.primary_macro_id AND tu.team_id = $1
                      OFFSET 0
                  ) tu ON TRUE
              )
          )
      )
), mailbox_state AS MATERIALIZED (
    -- Every matching message includes $3 as a non-draft participant, so if $3's
    -- own domain is blocked every matching thread is blocked and no message
    -- history needs to be read. A private $3 likewise withholds every thread.
    SELECT cb.*,
           (cb.has_personal_blocks OR cb.has_team_blocks OR cb.has_company_blocks) AS has_blocks,
           (
               (cb.has_personal_blocks OR cb.has_team_blocks OR cb.has_company_blocks)
               AND EXISTS (
                   SELECT 1 FROM (
                       SELECT lower(split_part($3, '@', 2)) AS suffix
                       UNION
                       SELECT substr(lower(split_part($3, '@', 2)), i + 1)
                       FROM generate_series(1, length(lower(split_part($3, '@', 2)))) i
                       WHERE substr(lower(split_part($3, '@', 2)), i, 1) = '.'
                   ) s
                   WHERE (
                       cb.has_personal_blocks
                       AND EXISTS (
                           SELECT 1 FROM crm_personal_email_blocklist b
                           WHERE b.team_id = $1 AND b.user_id = cb.owner
                             AND b.domain >= s.suffix AND b.domain <= s.suffix
                       )
                   ) OR (
                       cb.has_team_blocks
                       AND EXISTS (
                           SELECT 1 FROM crm_blocked_domains b
                           WHERE b.team_id = $1
                             AND b.domain >= s.suffix AND b.domain <= s.suffix
                       )
                   ) OR (
                       cb.has_company_blocks
                       AND EXISTS (
                           SELECT 1
                           FROM (
                               SELECT d.company_id
                               FROM crm_domains d
                               WHERE d.team_id = $1
                                 AND lower(d.domain) >= s.suffix AND lower(d.domain) <= s.suffix
                               OFFSET 0
                           ) d
                           JOIN LATERAL (
                               SELECT c.team_id, c.email_sync
                               FROM crm_companies c
                               WHERE c.id = d.company_id
                               OFFSET 0
                           ) c ON TRUE
                           WHERE c.team_id = $1 AND NOT c.email_sync
                       )
                   )
               )
           ) AS self_blocked,
           cb.has_private AND crm_email_address_private($1, $3) AS self_private
    FROM contributing_mailboxes cb
), selected_threads AS MATERIALIZED (
    SELECT r.thread_id
    FROM mailbox_state cb
    CROSS JOIN LATERAL (
        SELECT thread_id FROM crm_email_rule_threads
        WHERE team_id = cb.team_id AND user_id = cb.owner
          AND revision = cb.active_rule_revision
        OFFSET 0
    ) r
    WHERE cb.mode = 'selected' AND NOT cb.self_blocked
), selected_addresses AS MATERIALIZED (
    SELECT r.address
    FROM mailbox_state cb
    CROSS JOIN LATERAL (
        SELECT address FROM crm_email_rule_addresses
        WHERE team_id = cb.team_id AND user_id = cb.owner
          AND revision = cb.active_rule_revision
        OFFSET 0
    ) r
    WHERE cb.mode = 'selected' AND NOT cb.self_blocked
    UNION
    SELECT ce.email
    FROM mailbox_state cb
    CROSS JOIN LATERAL (
        SELECT contact_id FROM crm_email_rule_contacts
        WHERE team_id = cb.team_id AND user_id = cb.owner
          AND revision = cb.active_rule_revision
        OFFSET 0
    ) r
    JOIN LATERAL (
        SELECT id, team_id, company_id, hidden FROM crm_contacts
        WHERE id = r.contact_id OFFSET 0
    ) ct ON ct.team_id = cb.team_id
    LEFT JOIN LATERAL (
        SELECT team_id, hidden FROM crm_companies
        WHERE id = ct.company_id OFFSET 0
    ) co ON TRUE
    CROSS JOIN LATERAL (
        SELECT email FROM crm_contact_emails WHERE contact_id = ct.id OFFSET 0
    ) ce
    WHERE cb.mode = 'selected' AND NOT cb.self_blocked
      AND (NOT ct.hidden OR cb.team_role <> 'member')
      AND (ct.company_id IS NULL OR
           (co.team_id = cb.team_id AND (NOT co.hidden OR cb.team_role <> 'member')))
), selected_domains AS MATERIALIZED (
    SELECT r.domain
    FROM mailbox_state cb
    CROSS JOIN LATERAL (
        SELECT domain FROM crm_email_rule_domains
        WHERE team_id = cb.team_id AND user_id = cb.owner
          AND revision = cb.active_rule_revision
        OFFSET 0
    ) r
    WHERE cb.mode = 'selected' AND NOT cb.self_blocked
    UNION
    SELECT lower(d.domain)
    FROM mailbox_state cb
    CROSS JOIN LATERAL (
        SELECT company_id FROM crm_email_rule_companies
        WHERE team_id = cb.team_id AND user_id = cb.owner
          AND revision = cb.active_rule_revision
        OFFSET 0
    ) r
    JOIN LATERAL (
        SELECT id, team_id, hidden FROM crm_companies
        WHERE id = r.company_id OFFSET 0
    ) co ON co.team_id = cb.team_id
    CROSS JOIN LATERAL (
        SELECT domain, team_id FROM crm_domains
        WHERE company_id = co.id OFFSET 0
    ) d
    WHERE cb.mode = 'selected' AND NOT cb.self_blocked AND d.team_id = cb.team_id
      AND (NOT co.hidden OR cb.team_role <> 'member')
), active_mailbox AS MATERIALIZED (
    SELECT cb.*
    FROM mailbox_state cb
    WHERE NOT cb.self_blocked AND NOT cb.self_private
      AND (
          cb.mode = 'all'
          OR EXISTS (SELECT 1 FROM selected_threads)
          OR EXISTS (SELECT 1 FROM selected_addresses)
          OR EXISTS (SELECT 1 FROM selected_domains)
      )
), target_contacts AS MATERIALIZED (
    SELECT ec.id,
           row_number() OVER (ORDER BY ec.id) AS ord,
           count(*) OVER () AS cnt
    FROM active_mailbox am
    JOIN LATERAL (
        SELECT ec.id FROM email_contacts ec
        WHERE ec.link_id = $2 AND lower(ec.email_address) = $3
        OFFSET 0
    ) ec ON TRUE
), private_contacts AS MATERIALIZED (
    SELECT ct.id FROM crm_contacts ct
    WHERE ct.team_id = $1 AND ct.visibility = 'private'
    UNION
    SELECT ct.id
    FROM crm_companies co
    CROSS JOIN LATERAL (
        SELECT id, team_id FROM crm_contacts WHERE company_id = co.id OFFSET 0
    ) ct
    WHERE co.team_id = $1 AND co.visibility = 'private' AND ct.team_id = $1
), private_domains AS MATERIALIZED (
    SELECT DISTINCT lower(d.domain) AS domain
    FROM crm_companies co
    CROSS JOIN LATERAL (
        SELECT domain, team_id FROM crm_domains WHERE company_id = co.id OFFSET 0
    ) d
    WHERE co.team_id = $1 AND co.visibility = 'private' AND d.team_id = $1
), recipient_probe AS MATERIALIZED (
    SELECT r.message_id, r.contact_id
    FROM target_contacts tc
    JOIN LATERAL (
        SELECT r.message_id, r.contact_id
        FROM email_message_recipients r
        WHERE r.contact_id = tc.id
        ORDER BY r.message_id ASC
        LIMIT 201
    ) r ON TRUE
    LIMIT 201
), recipient_mode AS MATERIALIZED (
    SELECT count(*) > 200 AS is_large FROM recipient_probe
), matched_large_sent AS MATERIALIZED (
    -- Intersect the mailbox's sent messages and the target contact's recipient
    -- message IDs in a single GROUP BY pass (bounded by work_mem). Both inputs
    -- stream index-only (idx_email_messages_link_id_sent_date and
    -- idx_email_message_recipients_contact_id_message_id; ORDER BY keeps
    -- idx_email_messages_link_id_sent_date chosen over
    -- idx_email_messages_link_id_sent_covering even under stale statistics).
    -- Plans as HashAggregate (spilling to disk above work_mem) or
    -- Sort+GroupAggregate — never an unspilled HashSetOp, Nested Loop, or
    -- unhashed SubPlan under stale/underestimated stats or large match sets.
    SELECT id, max(internal_date_ts) AS internal_date_ts
    FROM (
        SELECT m.id, m.internal_date_ts, TRUE AS from_sent
        FROM (
            SELECT m.id, m.internal_date_ts
            FROM email_messages m
            WHERE (SELECT is_large FROM recipient_mode)
              AND m.link_id = $2 AND m.is_sent AND NOT m.is_draft
            ORDER BY m.internal_date_ts ASC NULLS LAST
            OFFSET 0
        ) m
        UNION ALL
        SELECT r.message_id AS id, NULL::timestamptz AS internal_date_ts, FALSE AS from_sent
        FROM target_contacts tc
        JOIN LATERAL (
            SELECT r.message_id
            FROM email_message_recipients r
            WHERE (SELECT is_large FROM recipient_mode)
              AND EXISTS (
                  SELECT 1 FROM email_messages m
                  WHERE m.link_id = $2 AND m.is_sent AND NOT m.is_draft
                  ORDER BY m.internal_date_ts ASC NULLS LAST
                  LIMIT 1
              )
              AND r.contact_id = tc.id
            ORDER BY r.message_id ASC
        ) r ON TRUE
    ) combined
    GROUP BY id
    HAVING bool_or(from_sent) AND bool_or(NOT from_sent)
), sent_messages AS MATERIALIZED (
    -- Small contacts (<= 200 recipient rows): resolve email_messages_pkey
    -- directly without touching idx_email_messages_link_id_sent_date.
    (
        SELECT DISTINCT ON (m.id)
               m.id, m.thread_id,
               COALESCE(m.internal_date_ts, m.created_at) AS occurred_at,
               rp.contact_id
        FROM (
            SELECT DISTINCT message_id, contact_id
            FROM recipient_probe
            WHERE NOT (SELECT is_large FROM recipient_mode)
        ) rp
        JOIN LATERAL (
            SELECT m.id, m.thread_id, m.link_id, m.is_sent, m.is_draft,
                   m.internal_date_ts, m.created_at, m.mailbox_state
            FROM email_messages m WHERE m.id = rp.message_id OFFSET 0
        ) m ON TRUE
        WHERE m.link_id = $2 AND m.is_sent AND NOT m.is_draft
          AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
        ORDER BY m.id, rp.contact_id ASC
    )
    UNION ALL
    -- Larger contacts (> 200 recipient rows, up to 500k+): non-null rows defer
    -- email_messages_pkey to the lazy LIMIT 32 probe; NULL internal_date_ts
    -- rows fetch created_at here so ordering is exact.
    SELECT m.id,
           NULL::uuid AS thread_id,
           COALESCE(m.internal_date_ts, null_m.created_at) AS occurred_at,
           CASE
               WHEN (SELECT cnt FROM target_contacts LIMIT 1) = 1
                   THEN (SELECT id FROM target_contacts LIMIT 1)
               ELSE NULL::uuid
           END AS contact_id
    FROM matched_large_sent m
    LEFT JOIN LATERAL (
        SELECT em.created_at
        FROM email_messages em
        WHERE m.internal_date_ts IS NULL AND em.id = m.id
        OFFSET 0
    ) null_m ON TRUE
), sent_message_count AS MATERIALIZED (
    SELECT count(*) AS cnt FROM sent_messages
), resolved_ends(
    stage, tc_ord, tc_cnt, has_sent, need_last_tie,
    first_at, first_id, first_thread, first_contact, first_is_sent,
    last_at, last_id, last_thread, last_contact, last_is_sent,
    sent_last_at, sent_last_id, sent_last_thread, sent_last_contact,
    failed_sent_threads
) AS (
    -- Stage machine sharing ONE per-thread eligibility predicate:
    --   0  -> 1 (earliest sent hit) / 10 (> 32 sent missed) / 2 (<= 32 sent missed)
    --   10 -> 1 (deduplicated earliest sent hit) / 2 (no eligible sent -> capped recv)
    --   1  -> 4 (latest sent hit) / 11 (latest 32 sent missed)
    --   11 -> 4 (deduplicated latest eligible sent)
    --   2  -> 12 (earliest 32 recv missed & > 32 exist) / 2 (next contact) / 3 (tie) / 6
    --   12 -> 4 (deduplicated earliest recv hit) / 6 (nothing eligible)
    --   3  -> 4 (exact timestamp tie-break for earliest received)
    --   4  -> 14 (latest 32 recv missed & > 32 exist) / 4 (next contact) / 5 (tie) / 6
    --   14 -> 6 (deduplicated latest received >= last_at)
    --   5  -> 6 (exact timestamp tie-break for latest message)
    --   6  : terminal row carrying final first_* and last_* witnesses
    SELECT 0, 0::bigint, COALESCE((SELECT cnt FROM target_contacts LIMIT 1), 0::bigint),
           FALSE, FALSE,
           NULL::timestamptz, NULL::uuid, NULL::uuid, NULL::uuid, NULL::boolean,
           NULL::timestamptz, NULL::uuid, NULL::uuid, NULL::uuid, NULL::boolean,
           NULL::timestamptz, NULL::uuid, NULL::uuid, NULL::uuid,
           NULL::uuid[]
    FROM active_mailbox
    WHERE EXISTS (SELECT 1 FROM target_contacts)
    UNION ALL
    SELECT CASE
               WHEN prev.stage = 0 AND picked.id IS NOT NULL THEN 1
               WHEN prev.stage = 0 AND (SELECT cnt FROM sent_message_count) > 32 THEN 10
               WHEN prev.stage = 0 THEN 2
               WHEN prev.stage = 10 AND picked.id IS NOT NULL THEN 1
               WHEN prev.stage = 10 THEN 2
               WHEN prev.stage = 1 AND picked.id IS NOT NULL THEN 4
               WHEN prev.stage = 1 THEN 11
               WHEN prev.stage = 11 THEN 4
               WHEN prev.stage = 2 AND picked.id IS NULL AND EXISTS (
                   SELECT 1
                   FROM (SELECT id FROM target_contacts WHERE ord = prev.tc_ord OFFSET 0) tc
                   JOIN LATERAL (
                       SELECT 1 FROM email_messages m
                       WHERE m.from_contact_id = tc.id
                         AND NOT m.is_sent AND NOT m.is_draft
                         AND COALESCE(m.internal_date_ts, m.created_at)
                             <= COALESCE(prev.first_at, 'infinity'::timestamptz)
                         AND m.link_id = $2
                         AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                       ORDER BY COALESCE(m.internal_date_ts, m.created_at) ASC
                       OFFSET 32 LIMIT 1
                   ) more ON TRUE
               ) THEN 12
               WHEN prev.stage = 2 AND prev.tc_ord < prev.tc_cnt THEN 2
               WHEN prev.stage = 2 AND COALESCE(picked.id, prev.first_id) IS NOT NULL THEN 3
               WHEN prev.stage = 2 THEN 6
               WHEN prev.stage = 12 AND picked.id IS NOT NULL THEN 4
               WHEN prev.stage = 12 THEN 6
               WHEN prev.stage = 3 THEN 4
               WHEN prev.stage = 4 AND picked.id IS NULL AND EXISTS (
                   SELECT 1
                   FROM (SELECT id FROM target_contacts WHERE ord = prev.tc_ord OFFSET 0) tc
                   JOIN LATERAL (
                       SELECT 1 FROM email_messages m
                       WHERE m.from_contact_id = tc.id
                         AND NOT m.is_sent AND NOT m.is_draft
                         AND COALESCE(m.internal_date_ts, m.created_at) >= prev.last_at
                         AND m.link_id = $2
                         AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                       ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC
                       OFFSET 32 LIMIT 1
                   ) more ON TRUE
               ) THEN 14
               WHEN prev.stage = 4 AND prev.tc_ord < prev.tc_cnt THEN 4
               WHEN prev.stage = 4 AND (prev.need_last_tie OR picked.id IS NOT NULL) THEN 5
               WHEN prev.stage = 4 THEN 6
               ELSE 6
           END,
           CASE
               WHEN prev.stage = 0 AND picked.id IS NULL
                    AND (SELECT cnt FROM sent_message_count) <= 32 THEN 1::bigint
               WHEN prev.stage = 10 AND picked.id IS NULL THEN 1::bigint
               WHEN prev.stage = 1 AND picked.id IS NOT NULL THEN 1::bigint
               WHEN prev.stage = 11 THEN 1::bigint
               WHEN prev.stage = 2 AND picked.id IS NULL AND EXISTS (
                   SELECT 1
                   FROM (SELECT id FROM target_contacts WHERE ord = prev.tc_ord OFFSET 0) tc
                   JOIN LATERAL (
                       SELECT 1 FROM email_messages m
                       WHERE m.from_contact_id = tc.id
                         AND NOT m.is_sent AND NOT m.is_draft
                         AND COALESCE(m.internal_date_ts, m.created_at)
                             <= COALESCE(prev.first_at, 'infinity'::timestamptz)
                         AND m.link_id = $2
                         AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                       ORDER BY COALESCE(m.internal_date_ts, m.created_at) ASC
                       OFFSET 32 LIMIT 1
                   ) more ON TRUE
               ) THEN 0::bigint
               WHEN prev.stage = 2 AND prev.tc_ord < prev.tc_cnt THEN prev.tc_ord + 1
               WHEN prev.stage = 12 AND picked.id IS NOT NULL THEN 1::bigint
               WHEN prev.stage = 3 THEN 1::bigint
               WHEN prev.stage = 4 AND picked.id IS NULL AND EXISTS (
                   SELECT 1
                   FROM (SELECT id FROM target_contacts WHERE ord = prev.tc_ord OFFSET 0) tc
                   JOIN LATERAL (
                       SELECT 1 FROM email_messages m
                       WHERE m.from_contact_id = tc.id
                         AND NOT m.is_sent AND NOT m.is_draft
                         AND COALESCE(m.internal_date_ts, m.created_at) >= prev.last_at
                         AND m.link_id = $2
                         AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                       ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC
                       OFFSET 32 LIMIT 1
                   ) more ON TRUE
               ) THEN 0::bigint
               WHEN prev.stage = 4 AND prev.tc_ord < prev.tc_cnt THEN prev.tc_ord + 1
               ELSE 0::bigint
           END,
           prev.tc_cnt,
           CASE
               WHEN prev.stage IN (0, 10) THEN picked.id IS NOT NULL AND picked.is_sent
               ELSE prev.has_sent
           END,
           CASE
               WHEN prev.stage = 4 THEN prev.need_last_tie OR picked.id IS NOT NULL
               ELSE FALSE
           END,
           -- first_*
           CASE
               WHEN prev.stage IN (0, 10, 12) THEN picked.occurred_at
               WHEN prev.stage = 2 AND picked.id IS NOT NULL
                    AND (prev.first_at IS NULL
                         OR (picked.occurred_at, picked.id, picked.contact_id)
                            < (prev.first_at, prev.first_id, prev.first_contact))
                    THEN picked.occurred_at
               WHEN prev.stage = 3 THEN picked.occurred_at
               ELSE prev.first_at
           END,
           CASE
               WHEN prev.stage IN (0, 10, 12) THEN picked.id
               WHEN prev.stage = 2 AND picked.id IS NOT NULL
                    AND (prev.first_at IS NULL
                         OR (picked.occurred_at, picked.id, picked.contact_id)
                            < (prev.first_at, prev.first_id, prev.first_contact))
                    THEN picked.id
               WHEN prev.stage = 3 THEN picked.id
               ELSE prev.first_id
           END,
           CASE
               WHEN prev.stage IN (0, 10, 12) THEN picked.thread_id
               WHEN prev.stage = 2 AND picked.id IS NOT NULL
                    AND (prev.first_at IS NULL
                         OR (picked.occurred_at, picked.id, picked.contact_id)
                            < (prev.first_at, prev.first_id, prev.first_contact))
                    THEN picked.thread_id
               WHEN prev.stage = 3 THEN picked.thread_id
               ELSE prev.first_thread
           END,
           CASE
               WHEN prev.stage IN (0, 10, 12) THEN picked.contact_id
               WHEN prev.stage = 2 AND picked.id IS NOT NULL
                    AND (prev.first_at IS NULL
                         OR (picked.occurred_at, picked.id, picked.contact_id)
                            < (prev.first_at, prev.first_id, prev.first_contact))
                    THEN picked.contact_id
               WHEN prev.stage = 3 THEN picked.contact_id
               ELSE prev.first_contact
           END,
           CASE
               WHEN prev.stage IN (0, 10, 12) THEN picked.is_sent
               WHEN prev.stage = 2 AND picked.id IS NOT NULL
                    AND (prev.first_at IS NULL
                         OR (picked.occurred_at, picked.id, picked.contact_id)
                            < (prev.first_at, prev.first_id, prev.first_contact))
                    THEN picked.is_sent
               WHEN prev.stage = 3 THEN picked.is_sent
               ELSE prev.first_is_sent
           END,
           -- last_*
           CASE
               WHEN prev.stage IN (1, 11, 12) THEN picked.occurred_at
               WHEN prev.stage = 3 THEN picked.occurred_at
               WHEN prev.stage IN (4, 14) AND picked.id IS NOT NULL
                    AND (prev.last_at IS NULL OR picked.occurred_at > prev.last_at
                         OR (picked.occurred_at = prev.last_at
                             AND (picked.id, picked.contact_id) < (prev.last_id, prev.last_contact)))
                    THEN picked.occurred_at
               WHEN prev.stage = 5 THEN picked.occurred_at
               ELSE prev.last_at
           END,
           CASE
               WHEN prev.stage IN (1, 11, 12) THEN picked.id
               WHEN prev.stage = 3 THEN picked.id
               WHEN prev.stage IN (4, 14) AND picked.id IS NOT NULL
                    AND (prev.last_at IS NULL OR picked.occurred_at > prev.last_at
                         OR (picked.occurred_at = prev.last_at
                             AND (picked.id, picked.contact_id) < (prev.last_id, prev.last_contact)))
                    THEN picked.id
               WHEN prev.stage = 5 THEN picked.id
               ELSE prev.last_id
           END,
           CASE
               WHEN prev.stage IN (1, 11, 12) THEN picked.thread_id
               WHEN prev.stage = 3 THEN picked.thread_id
               WHEN prev.stage IN (4, 14) AND picked.id IS NOT NULL
                    AND (prev.last_at IS NULL OR picked.occurred_at > prev.last_at
                         OR (picked.occurred_at = prev.last_at
                             AND (picked.id, picked.contact_id) < (prev.last_id, prev.last_contact)))
                    THEN picked.thread_id
               WHEN prev.stage = 5 THEN picked.thread_id
               ELSE prev.last_thread
           END,
           CASE
               WHEN prev.stage IN (1, 11, 12) THEN picked.contact_id
               WHEN prev.stage = 3 THEN picked.contact_id
               WHEN prev.stage IN (4, 14) AND picked.id IS NOT NULL
                    AND (prev.last_at IS NULL OR picked.occurred_at > prev.last_at
                         OR (picked.occurred_at = prev.last_at
                             AND (picked.id, picked.contact_id) < (prev.last_id, prev.last_contact)))
                    THEN picked.contact_id
               WHEN prev.stage = 5 THEN picked.contact_id
               ELSE prev.last_contact
           END,
           CASE
               WHEN prev.stage IN (1, 11, 12) THEN picked.is_sent
               WHEN prev.stage = 3 THEN picked.is_sent
               WHEN prev.stage IN (4, 14) AND picked.id IS NOT NULL
                    AND (prev.last_at IS NULL OR picked.occurred_at > prev.last_at
                         OR (picked.occurred_at = prev.last_at
                             AND (picked.id, picked.contact_id) < (prev.last_id, prev.last_contact)))
                    THEN picked.is_sent
               WHEN prev.stage = 5 THEN picked.is_sent
               ELSE prev.last_is_sent
           END,
           -- sent_last_* (preserved for exact tie-break in stage 5)
           CASE WHEN prev.stage IN (1, 11) THEN picked.occurred_at ELSE prev.sent_last_at END,
           CASE WHEN prev.stage IN (1, 11) THEN picked.id ELSE prev.sent_last_id END,
           CASE WHEN prev.stage IN (1, 11) THEN picked.thread_id ELSE prev.sent_last_thread END,
           CASE WHEN prev.stage IN (1, 11) THEN picked.contact_id ELSE prev.sent_last_contact END,
           -- failed_sent_threads: carry Stage 10's deduplicated sent thread IDs
           -- into Stage 2/12 so Stage 12 skips them without re-probing
           -- email_messages_pkey; cleared once Stage 2 finishes.
           CASE
               WHEN prev.stage = 10 AND picked.id IS NULL THEN picked.failed_sent_threads
               WHEN prev.stage = 2 AND (picked.id IS NULL OR prev.tc_ord < prev.tc_cnt)
                   THEN prev.failed_sent_threads
               ELSE NULL::uuid[]
           END
    FROM resolved_ends prev
    JOIN active_mailbox cb ON TRUE
    LEFT JOIN LATERAL (
        WITH s10_dedup AS MATERIALIZED (
            -- Stage 10 candidate set: deduplicated sent messages by thread_id.
            -- Materialized inside the lateral so a full miss hands its thread
            -- IDs straight to Stage 12 without re-probing email_messages_pkey.
            SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
            FROM (
                SELECT sm.id,
                       COALESCE(sm.thread_id, m.thread_id) AS thread_id,
                       TRUE AS is_sent,
                       sm.occurred_at,
                       sm.contact_id
                FROM sent_messages sm
                LEFT JOIN LATERAL (
                    SELECT m.thread_id, m.mailbox_state
                    FROM email_messages m
                    WHERE sm.thread_id IS NULL AND m.id = sm.id
                    OFFSET 0
                ) m ON TRUE
                WHERE prev.stage = 10
                  AND (sm.thread_id IS NOT NULL
                       OR NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false))
            ) s10_raw
            ORDER BY thread_id, occurred_at ASC, id ASC, contact_id ASC
        ), chosen AS MATERIALIZED (
            SELECT stage_msg.id, stage_msg.thread_id, stage_msg.is_sent, stage_msg.occurred_at,
                   COALESCE(
                       stage_msg.contact_id,
                       (
                           SELECT tc.id
                           FROM target_contacts tc
                           WHERE EXISTS (
                               SELECT 1 FROM email_message_recipients r
                               WHERE r.message_id = stage_msg.id
                                 AND r.contact_id >= tc.id AND r.contact_id <= tc.id
                           )
                           ORDER BY tc.id ASC
                           LIMIT 1
                       )
                   ) AS contact_id
            FROM (
            (
                -- Stage 0: earliest 32 sent messages, deduplicated by thread_id
                -- before per-thread eligibility checks.
                SELECT * FROM (
                    SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT sm.id,
                               COALESCE(sm.thread_id, m.thread_id) AS thread_id,
                               TRUE AS is_sent,
                               sm.occurred_at,
                               sm.contact_id
                        FROM (
                            SELECT id, thread_id, occurred_at, contact_id
                            FROM sent_messages
                            WHERE prev.stage = 0
                            ORDER BY occurred_at ASC, id ASC, contact_id ASC
                            LIMIT 32
                        ) sm
                        LEFT JOIN LATERAL (
                            SELECT m.thread_id, m.mailbox_state
                            FROM email_messages m
                            WHERE sm.thread_id IS NULL AND m.id = sm.id
                            OFFSET 0
                        ) m ON TRUE
                        WHERE sm.thread_id IS NOT NULL
                           OR NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                    ) s0_raw
                    ORDER BY thread_id, occurred_at ASC, id ASC, contact_id ASC
                ) s0_dedup
                ORDER BY occurred_at ASC, id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 10: fallback when all 32 earliest sent messages were
                -- ineligible. Deduplicates sent messages by thread_id first;
                -- if an eligible sent message exists it always beats received
                -- mail for first_at (is_sent DESC), so received history is
                -- only probed via Stage 2 when no eligible sent message exists.
                SELECT id, thread_id, is_sent, occurred_at, contact_id
                FROM s10_dedup
                ORDER BY occurred_at ASC, id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 1: latest 32 sent messages, deduplicated by thread_id.
                SELECT * FROM (
                    SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT sm.id,
                               COALESCE(sm.thread_id, m.thread_id) AS thread_id,
                               TRUE AS is_sent,
                               sm.occurred_at,
                               sm.contact_id
                        FROM (
                            SELECT id, thread_id, occurred_at, contact_id
                            FROM sent_messages
                            WHERE prev.stage = 1
                            ORDER BY occurred_at DESC, id ASC, contact_id ASC
                            LIMIT 32
                        ) sm
                        LEFT JOIN LATERAL (
                            SELECT m.thread_id, m.mailbox_state
                            FROM email_messages m
                            WHERE sm.thread_id IS NULL AND m.id = sm.id
                            OFFSET 0
                        ) m ON TRUE
                        WHERE sm.thread_id IS NOT NULL
                           OR NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                    ) s1_raw
                    ORDER BY thread_id, occurred_at DESC, id ASC, contact_id ASC
                ) s1_dedup
                ORDER BY occurred_at DESC, id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 11: deduplicated latest sent fallback when all 32 latest
                -- sent messages were ineligible.
                SELECT * FROM (
                    SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT sm.id,
                               COALESCE(sm.thread_id, m.thread_id) AS thread_id,
                               TRUE AS is_sent,
                               sm.occurred_at,
                               sm.contact_id
                        FROM sent_messages sm
                        LEFT JOIN LATERAL (
                            SELECT m.thread_id, m.mailbox_state
                            FROM email_messages m
                            WHERE sm.thread_id IS NULL AND m.id = sm.id
                            OFFSET 0
                        ) m ON TRUE
                        WHERE prev.stage = 11
                          AND (sm.thread_id IS NOT NULL
                               OR NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false))
                    ) s11_raw
                    ORDER BY thread_id, occurred_at DESC, id ASC, contact_id ASC
                ) s11
                ORDER BY occurred_at DESC, id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 2: earliest 32 received messages for target_contacts[tc_ord],
                -- deduplicated by thread_id before per-thread eligibility checks.
                -- Skip threads Stage 10 already rejected while keeping the
                -- 32-row cap and Stage 12 fallback count unchanged.
                SELECT * FROM (
                    SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT m.id, m.thread_id, FALSE AS is_sent,
                               COALESCE(m.internal_date_ts, m.created_at) AS occurred_at,
                               tc.id AS contact_id
                        FROM (
                            SELECT id FROM target_contacts
                            WHERE prev.stage = 2 AND ord = prev.tc_ord
                            OFFSET 0
                        ) tc
                        JOIN LATERAL (
                            SELECT m.id, m.thread_id, m.internal_date_ts, m.created_at
                            FROM email_messages m
                            WHERE m.from_contact_id = tc.id
                              AND NOT m.is_sent AND NOT m.is_draft
                              AND COALESCE(m.internal_date_ts, m.created_at)
                                  <= COALESCE(prev.first_at, 'infinity'::timestamptz)
                              AND m.link_id = $2
                              AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                            ORDER BY COALESCE(m.internal_date_ts, m.created_at) ASC
                            LIMIT 32
                        ) m ON TRUE
                    ) s2_raw
                    ORDER BY thread_id, occurred_at ASC, id ASC, contact_id ASC
                ) s2_dedup
                WHERE prev.failed_sent_threads IS NULL
                   OR NOT COALESCE(thread_id = ANY(prev.failed_sent_threads), FALSE)
                ORDER BY occurred_at ASC, id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 12: deduplicated earliest received fallback across all
                -- target_contacts when 32 earliest received rows were ineligible.
                -- Any thread present in sent_messages was already proven
                -- ineligible by Stage 0/10, so exclude it via GROUP BY before
                -- per-thread participant/blocklist checks.
                SELECT s12.id, s12.thread_id, FALSE AS is_sent,
                       s12.occurred_at, s12.contact_id
                FROM (
                    SELECT thread_id,
                           (array_agg(id) FILTER (WHERE from_recv))[1] AS id,
                           max(occurred_at) AS occurred_at,
                           (array_agg(contact_id) FILTER (WHERE from_recv))[1] AS contact_id
                    FROM (
                        (
                            SELECT DISTINCT ON (thread_id)
                                   id, thread_id, occurred_at, contact_id, TRUE AS from_recv
                            FROM (
                                SELECT m.id, m.thread_id,
                                       COALESCE(m.internal_date_ts, m.created_at) AS occurred_at,
                                       tc.id AS contact_id
                                FROM (
                                    SELECT id FROM target_contacts WHERE prev.stage = 12 OFFSET 0
                                ) tc
                                JOIN LATERAL (
                                    SELECT m.id, m.thread_id, m.link_id, m.internal_date_ts, m.created_at, m.mailbox_state
                                    FROM email_messages m
                                    WHERE m.from_contact_id = tc.id
                                      AND NOT m.is_sent AND NOT m.is_draft
                                      AND COALESCE(m.internal_date_ts, m.created_at)
                                          <= COALESCE(prev.first_at, 'infinity'::timestamptz)
                                    ORDER BY COALESCE(m.internal_date_ts, m.created_at) ASC
                                ) m ON TRUE
                                WHERE m.link_id = $2
                                  AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                            ) s12_recv
                            ORDER BY thread_id, occurred_at ASC, id ASC, contact_id ASC
                        )
                        UNION ALL
                        SELECT NULL::uuid AS id,
                               tid AS thread_id,
                               NULL::timestamptz AS occurred_at,
                               NULL::uuid AS contact_id,
                               FALSE AS from_recv
                        FROM unnest(prev.failed_sent_threads) AS tid
                        WHERE prev.stage = 12 AND prev.failed_sent_threads IS NOT NULL
                        UNION ALL
                        SELECT NULL::uuid AS id,
                               COALESCE(sm.thread_id, m.thread_id) AS thread_id,
                               NULL::timestamptz AS occurred_at,
                               NULL::uuid AS contact_id,
                               FALSE AS from_recv
                        FROM sent_messages sm
                        LEFT JOIN LATERAL (
                            SELECT m.thread_id, m.mailbox_state
                            FROM email_messages m
                            WHERE sm.thread_id IS NULL AND m.id = sm.id
                            OFFSET 0
                        ) m ON TRUE
                        WHERE prev.stage = 12 AND prev.failed_sent_threads IS NULL
                          AND (sm.thread_id IS NOT NULL
                               OR NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false))
                    ) s12_raw
                    GROUP BY thread_id
                    HAVING bool_or(from_recv) AND NOT bool_or(NOT from_recv)
                ) s12
                ORDER BY s12.occurred_at ASC, s12.id ASC, s12.contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 3: exact timestamp tie-break for earliest received message,
                -- deduplicated by thread_id.
                SELECT * FROM (
                    SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT m.id, m.thread_id, FALSE AS is_sent,
                               COALESCE(m.internal_date_ts, m.created_at) AS occurred_at,
                               tc.id AS contact_id
                        FROM (
                            SELECT id FROM target_contacts WHERE prev.stage = 3 OFFSET 0
                        ) tc
                        JOIN LATERAL (
                            SELECT m.id, m.thread_id, m.link_id, m.internal_date_ts, m.created_at, m.mailbox_state
                            FROM email_messages m
                            WHERE m.from_contact_id = tc.id
                              AND NOT m.is_sent AND NOT m.is_draft
                              AND COALESCE(m.internal_date_ts, m.created_at) >= prev.first_at
                              AND COALESCE(m.internal_date_ts, m.created_at) <= prev.first_at
                            OFFSET 0
                        ) m ON TRUE
                        WHERE m.link_id = $2
                          AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                    ) s3_raw
                    ORDER BY thread_id, id ASC, contact_id ASC
                ) s3_tie
                ORDER BY id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 4: latest 32 received messages (>= prev.last_at) for
                -- target_contacts[tc_ord], deduplicated by thread_id.
                SELECT * FROM (
                    SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT m.id, m.thread_id, FALSE AS is_sent,
                               COALESCE(m.internal_date_ts, m.created_at) AS occurred_at,
                               tc.id AS contact_id
                        FROM (
                            SELECT id FROM target_contacts
                            WHERE prev.stage = 4 AND ord = prev.tc_ord
                            OFFSET 0
                        ) tc
                        JOIN LATERAL (
                            SELECT m.id, m.thread_id, m.internal_date_ts, m.created_at
                            FROM email_messages m
                            WHERE m.from_contact_id = tc.id
                              AND NOT m.is_sent AND NOT m.is_draft
                              AND COALESCE(m.internal_date_ts, m.created_at) >= prev.last_at
                              AND m.link_id = $2
                              AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                            ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC
                            LIMIT 32
                        ) m ON TRUE
                    ) s4_raw
                    ORDER BY thread_id, occurred_at DESC, id ASC, contact_id ASC
                ) s4_dedup
                ORDER BY occurred_at DESC, id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 14: deduplicated latest received fallback across all
                -- target_contacts when 32 latest received rows were ineligible.
                SELECT * FROM (
                    SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT m.id, m.thread_id, FALSE AS is_sent,
                               COALESCE(m.internal_date_ts, m.created_at) AS occurred_at,
                               tc.id AS contact_id
                        FROM (
                            SELECT id FROM target_contacts WHERE prev.stage = 14 OFFSET 0
                        ) tc
                        JOIN LATERAL (
                            SELECT m.id, m.thread_id, m.link_id, m.internal_date_ts, m.created_at, m.mailbox_state
                            FROM email_messages m
                            WHERE m.from_contact_id = tc.id
                              AND NOT m.is_sent AND NOT m.is_draft
                              AND COALESCE(m.internal_date_ts, m.created_at) >= prev.last_at
                            ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC
                        ) m ON TRUE
                        WHERE m.link_id = $2
                          AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                    ) s14_raw
                    ORDER BY thread_id, occurred_at DESC, id ASC, contact_id ASC
                ) s14
                ORDER BY occurred_at DESC, id ASC, contact_id ASC
                OFFSET 0
            )
            UNION ALL
            (
                -- Stage 5: exact timestamp tie-break for latest message at
                -- prev.last_at, deduplicated by thread_id on received mail.
                SELECT * FROM (
                    SELECT id, thread_id, is_sent, occurred_at, contact_id
                    FROM (
                        SELECT DISTINCT ON (thread_id) id, thread_id, is_sent, occurred_at, contact_id
                        FROM (
                            SELECT m.id, m.thread_id, FALSE AS is_sent,
                                   COALESCE(m.internal_date_ts, m.created_at) AS occurred_at,
                                   tc.id AS contact_id
                            FROM (
                                SELECT id FROM target_contacts WHERE prev.stage = 5 OFFSET 0
                            ) tc
                            JOIN LATERAL (
                                SELECT m.id, m.thread_id, m.link_id, m.internal_date_ts, m.created_at, m.mailbox_state
                                FROM email_messages m
                                WHERE m.from_contact_id = tc.id
                                  AND NOT m.is_sent AND NOT m.is_draft
                                  AND COALESCE(m.internal_date_ts, m.created_at) >= prev.last_at
                                  AND COALESCE(m.internal_date_ts, m.created_at) <= prev.last_at
                                OFFSET 0
                            ) m ON TRUE
                            WHERE m.link_id = $2
                              AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
                        ) s5_recv
                        ORDER BY thread_id, id ASC, contact_id ASC
                    ) s5_recv_dedup
                    UNION ALL
                    SELECT prev.sent_last_id, prev.sent_last_thread, TRUE,
                           prev.sent_last_at, prev.sent_last_contact
                    WHERE prev.stage = 5 AND prev.sent_last_at = prev.last_at
                ) s5_tie
                ORDER BY id ASC, contact_id ASC
                OFFSET 0
            )
        ) stage_msg
        -- Single per-thread eligibility predicate shared by every stage.
        -- Threads already proven eligible by an earlier stage short-circuit.
        WHERE stage_msg.thread_id = prev.first_thread
           OR stage_msg.thread_id = prev.last_thread
           OR stage_msg.thread_id = prev.sent_last_thread
           OR (
               -- crm_email_thread_allowed refuses a thread a system rule
               -- withholds (hidden_reason: Macro's sign-in mail).
               EXISTS (
                   SELECT 1 FROM (
                       SELECT link_id, hidden_reason FROM email_threads
                       WHERE id = stage_msg.thread_id OFFSET 0
                   ) t WHERE t.link_id = cb.link_id AND t.hidden_reason IS NULL
               )
               AND NOT EXISTS (
                   SELECT 1 FROM (
                       SELECT link_id FROM crm_email_thread_exclusions
                       WHERE team_id = $1 AND user_id = cb.owner AND thread_id = stage_msg.thread_id
                       OFFSET 0
                   ) e WHERE e.link_id = cb.link_id
               )
               AND NOT (
                   cb.excludes_elsewhere
                   AND crm_email_thread_excluded($1, cb.owner, cb.link_id, stage_msg.thread_id)
               )
               -- crm_email_thread_private, against private contacts and domains
               -- resolved once per scan: a nested SQL function call per thread is
               -- planned again on every call. self_private settled the target's
               -- own contacts.
               AND NOT (cb.has_private AND EXISTS (
                   SELECT 1
                   FROM email_messages pm
                   CROSS JOIN LATERAL (
                       SELECT pm.from_contact_id AS contact_id
                       WHERE pm.from_contact_id IS NOT NULL
                       UNION ALL
                       SELECT r.contact_id FROM email_message_recipients r
                       WHERE r.message_id = pm.id
                   ) p
                   CROSS JOIN LATERAL (
                       SELECT email_address FROM email_contacts WHERE id = p.contact_id OFFSET 0
                   ) ec
                   WHERE pm.thread_id = stage_msg.thread_id
                     AND p.contact_id NOT IN (SELECT id FROM target_contacts)
                     AND (
                         EXISTS (
                             SELECT 1
                             FROM (
                                 SELECT contact_id FROM crm_contact_emails
                                 WHERE team_id = $1
                                   AND email BETWEEN lower(btrim(ec.email_address))
                                                 AND lower(btrim(ec.email_address))
                                 ORDER BY email, contact_id
                                 OFFSET 0
                             ) ce
                             WHERE (ce.contact_id IN (SELECT id FROM private_contacts)) IS TRUE
                         )
                         OR (
                             EXISTS (SELECT 1 FROM private_domains)
                             AND EXISTS (
                                 SELECT 1
                                 FROM (SELECT lower(split_part(btrim(ec.email_address), '@', 2)) AS domain) pd
                                 CROSS JOIN LATERAL (
                                     SELECT pd.domain AS suffix
                                     UNION ALL
                                     SELECT substr(pd.domain, dot + 1)
                                     FROM generate_series(1, length(pd.domain)) dot
                                     WHERE substr(pd.domain, dot, 1) = '.'
                                 ) suffix
                                 WHERE suffix.suffix IN (SELECT domain FROM private_domains)
                             )
                         )
                     )
               ))
               AND (
                   (cb.mode = 'all' AND NOT cb.has_blocks)
                   OR (
                       cb.mode = 'selected'
                       AND NOT cb.has_blocks
                       AND (stage_msg.thread_id IN (SELECT thread_id FROM selected_threads)) IS TRUE
                   )
                   OR EXISTS (
                       WITH tm AS MATERIALIZED (
                           SELECT id, from_contact_id
                           FROM email_messages
                           WHERE thread_id = stage_msg.thread_id AND NOT is_draft
                       ), tp_contacts AS MATERIALIZED (
                           SELECT from_contact_id AS contact_id FROM tm WHERE from_contact_id IS NOT NULL
                           UNION
                           SELECT r.contact_id
                           FROM tm
                           CROSS JOIN LATERAL (
                               SELECT r.contact_id
                               FROM email_message_recipients r
                               WHERE r.message_id = tm.id
                               OFFSET 0
                           ) r
                       ), tp AS MATERIALIZED (
                           SELECT DISTINCT lower(ec.email_address) AS address,
                                  lower(split_part(ec.email_address, '@', 2)) AS domain
                           FROM tp_contacts p
                           JOIN LATERAL (
                               SELECT email_address FROM email_contacts WHERE id = p.contact_id OFFSET 0
                           ) ec ON TRUE
                       )
                       SELECT 1
                       WHERE CASE
                           WHEN cb.mode = 'all'
                             OR (stage_msg.thread_id IN (SELECT thread_id FROM selected_threads)) IS TRUE
                             OR EXISTS (
                                 SELECT 1 FROM tp
                                 WHERE (tp.address IN (SELECT address FROM selected_addresses)) IS TRUE
                                    OR EXISTS (
                                        SELECT 1 FROM (
                                            SELECT tp.domain AS suffix
                                            UNION ALL
                                            SELECT substr(tp.domain, i + 1)
                                            FROM generate_series(1, length(tp.domain)) i
                                            WHERE substr(tp.domain, i, 1) = '.'
                                        ) s
                                        WHERE (s.suffix IN (SELECT domain FROM selected_domains)) IS TRUE
                                    )
                             )
                           THEN (
                               NOT cb.has_blocks
                               OR NOT EXISTS (
                                   SELECT 1 FROM (SELECT DISTINCT domain FROM tp) td
                                   CROSS JOIN LATERAL (
                                       SELECT td.domain AS suffix
                                       UNION
                                       SELECT substr(td.domain, i + 1)
                                       FROM generate_series(1, length(td.domain)) i
                                       WHERE substr(td.domain, i, 1) = '.'
                                   ) s
                                   WHERE (
                                       cb.has_personal_blocks
                                       AND EXISTS (
                                           SELECT 1 FROM crm_personal_email_blocklist b
                                           WHERE b.team_id = $1 AND b.user_id = cb.owner
                                             AND b.domain >= s.suffix AND b.domain <= s.suffix
                                       )
                                   ) OR (
                                       cb.has_team_blocks
                                       AND EXISTS (
                                           SELECT 1 FROM crm_blocked_domains b
                                           WHERE b.team_id = $1
                                             AND b.domain >= s.suffix AND b.domain <= s.suffix
                                       )
                                   ) OR (
                                       cb.has_company_blocks
                                       AND EXISTS (
                                           SELECT 1
                                           FROM (
                                               SELECT d.company_id
                                               FROM crm_domains d
                                               WHERE d.team_id = $1
                                                 AND lower(d.domain) >= s.suffix AND lower(d.domain) <= s.suffix
                                               OFFSET 0
                                           ) d
                                           JOIN LATERAL (
                                               SELECT c.team_id, c.email_sync
                                               FROM crm_companies c
                                               WHERE c.id = d.company_id
                                               OFFSET 0
                                           ) c ON TRUE
                                           WHERE c.team_id = $1 AND NOT c.email_sync
                                       )
                                   )
                               )
                           )
                           ELSE FALSE
                       END
                   )
               )
           )
            LIMIT 1
        )
        SELECT c.id, c.thread_id, c.is_sent, c.occurred_at, c.contact_id,
               CASE
                   WHEN prev.stage = 10 AND c.id IS NULL
                       THEN COALESCE(ARRAY(SELECT thread_id FROM s10_dedup), '{}'::uuid[])
                   ELSE NULL::uuid[]
               END AS failed_sent_threads
        FROM (VALUES (1)) step_row(dummy)
        LEFT JOIN chosen c ON TRUE
    ) picked ON TRUE
    WHERE prev.stage < 6 OR prev.stage >= 10
)
SELECT res.first_at,
       res.last_at,
       res.first_is_sent AS is_sent,
       res.first_id AS first_message_id,
       res.first_thread AS first_thread_id,
       res.first_contact AS first_contact_id,
       res.last_id AS last_message_id,
       res.last_thread AS last_thread_id,
       res.last_contact AS last_contact_id,
       res.last_is_sent,
       COALESCE((
           -- Read the rule set only for a shared inbox whose admin delegate
           -- could have authored hidden targets.
           SELECT CASE
              WHEN cb.owner_kind = 'shared'
               AND cb.mode = 'selected'
               AND cb.team_role <> 'member'
              THEN (
                  EXISTS (
                      SELECT 1
                      FROM (
                          SELECT contact_id
                          FROM crm_email_rule_contacts
                          WHERE team_id = cb.team_id
                            AND user_id = cb.owner
                            AND revision = cb.active_rule_revision
                          OFFSET 0
                      ) rc
                      CROSS JOIN LATERAL (
                          SELECT team_id, company_id, hidden
                          FROM crm_contacts
                          WHERE id = rc.contact_id
                          OFFSET 0
                      ) ct
                      LEFT JOIN LATERAL (
                          SELECT team_id, hidden
                          FROM crm_companies
                          WHERE id = ct.company_id
                          OFFSET 0
                      ) co ON TRUE
                      WHERE ct.team_id = cb.team_id
                        AND (
                            ct.hidden
                            OR (ct.company_id IS NOT NULL AND co.team_id = cb.team_id AND co.hidden)
                        )
                  )
                  OR EXISTS (
                      SELECT 1
                      FROM (
                          SELECT company_id
                          FROM crm_email_rule_companies
                          WHERE team_id = cb.team_id
                            AND user_id = cb.owner
                            AND revision = cb.active_rule_revision
                          OFFSET 0
                      ) rco
                      CROSS JOIN LATERAL (
                          SELECT team_id, hidden
                          FROM crm_companies
                          WHERE id = rco.company_id
                          OFFSET 0
                      ) co
                      WHERE co.team_id = cb.team_id
                        AND co.hidden
                  )
              )
              ELSE FALSE
           END
           FROM contributing_mailboxes cb
           LIMIT 1
       ), FALSE) AS "requires_shared_admin_delegate!"
FROM (VALUES (1)) singleton(dummy)
LEFT JOIN resolved_ends res ON res.stage = 6
