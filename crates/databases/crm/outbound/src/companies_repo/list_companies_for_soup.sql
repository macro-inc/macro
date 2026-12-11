-- Each sort reads the companies this user has viewed from their history, and
-- the rest of the team from an index in the sort's order, stopping after $3
-- rows either way. Branch conditions on parameters alone are checked once per
-- execution, so only the requested sort's branches run, also under a cached
-- generic plan. A single ORDER BY CASE $4 reads and sorts the whole team.
--
-- Viewed companies get their own branch because a generic plan can look up a
-- company's view time by scanning the user's whole history for each company.
-- Small explicit-ID batches read their view times once, before the join.
-- Larger explicit sets retain their previous join, as they can exceed the
-- returned page size.
--
-- $9 narrows every branch to the companies whose name (their own, else a
-- domain's directory name) or a domain contains it, case-insensitively, so a
-- search keeps the list's sort and paging. On the team branches a rare match
-- reads the team in index order, probing each company's domains.
WITH listed_views AS MATERIALIZED (
    -- The view times of a small explicit set, read once: whichever history
    -- index the planner picks bounds the read by the listed ids or by the
    -- viewer's company history. A seek per company, planned for a viewer with
    -- a long history, sorted that whole history once for every company. The
    -- ids come back as uuids: the join below may compare every company with
    -- every view, and a text join would cast each company's id each time.
    SELECT "itemId"::uuid AS company_id, "updatedAt"
    FROM "UserHistory"
    WHERE cardinality($2::uuid[]) BETWEEN 1 AND 500
      AND "userId" = $8
      AND "itemType" = 'crm_company'
      AND "itemId" IN (SELECT listed::text FROM unnest($2::uuid[]) AS listed)
),
limited_companies AS (
    SELECT *
    FROM (
        -- Explicit ids are few, so this branch has no index order or limit.
        (
            SELECT
                c.id, c.team_id, c.custom_name, c.custom_logo_file_id, c.email_sync, c.hidden,
                c.visibility, c.first_interaction, c.last_interaction,
                CASE $4
                    WHEN 'created_at' THEN c.first_interaction
                    WHEN 'viewed_at' THEN uh."updatedAt"
                    WHEN 'viewed_updated'
                        THEN COALESCE(uh."updatedAt", c.last_interaction)
                    ELSE c.last_interaction
                END AS sort_ts,
                uh."updatedAt"::timestamptz AS viewed_at
            FROM (
                -- The ID alone must choose the index. With the team predicate
                -- inside this fence, stale estimates can scan the entire team
                -- for a small explicit set. ANY retains duplicate-ID semantics.
                SELECT id, team_id, custom_name, custom_logo_file_id, email_sync, hidden,
                       visibility, user_id, first_interaction, last_interaction
                FROM crm_companies
                WHERE id = ANY($2::uuid[])
                OFFSET 0
            ) c
            LEFT JOIN listed_views uh ON uh.company_id = c.id
            WHERE cardinality($2::uuid[]) BETWEEN 1 AND 500
              AND c.team_id = $1
              AND (c.visibility = 'team' OR c.user_id = $10)
              AND ($5::bool IS NULL OR c.hidden = $5::bool)
              AND ($9::text IS NULL
                   OR STRPOS(LOWER(c.custom_name), LOWER($9::text)) > 0
                   OR EXISTS (
                       SELECT 1 FROM crm_domains d
                       LEFT JOIN crm_domain_directory dd
                           ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                       WHERE d.company_id = c.id
                         AND (STRPOS(LOWER(d.domain), LOWER($9::text)) > 0
                              OR STRPOS(LOWER(dd.name), LOWER($9::text)) > 0)))
        )
        UNION ALL
        -- Soup filters can contain more IDs than the rule/loader batch cap.
        -- Keep their previous set-based plan: forcing ID probes and history
        -- seeks on a large set can cost more than its existing joins.
        (
            SELECT
                c.id, c.team_id, c.custom_name, c.custom_logo_file_id, c.email_sync, c.hidden,
                c.visibility, c.first_interaction, c.last_interaction,
                CASE $4
                    WHEN 'created_at' THEN c.first_interaction
                    WHEN 'viewed_at' THEN uh."updatedAt"
                    WHEN 'viewed_updated'
                        THEN COALESCE(uh."updatedAt", c.last_interaction)
                    ELSE c.last_interaction
                END AS sort_ts,
                uh."updatedAt"::timestamptz AS viewed_at
            FROM crm_companies c
            LEFT JOIN "UserHistory" uh
                ON uh."itemId" = c.id::text
               AND uh."itemType" = 'crm_company'
               AND uh."userId" = $8
            WHERE cardinality($2::uuid[]) > 500
              AND c.id = ANY($2::uuid[])
              AND c.team_id = $1
              AND (c.visibility = 'team' OR c.user_id = $10)
              AND c.hidden = COALESCE($5::bool, FALSE)
              AND ($9::text IS NULL
                   OR STRPOS(LOWER(c.custom_name), LOWER($9::text)) > 0
                   OR EXISTS (
                       SELECT 1 FROM crm_domains d
                       LEFT JOIN crm_domain_directory dd
                           ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                       WHERE d.company_id = c.id
                         AND (STRPOS(LOWER(d.domain), LOWER($9::text)) > 0
                              OR STRPOS(LOWER(dd.name), LOWER($9::text)) > 0)))
        )
        UNION ALL
        -- Companies the user has viewed, under every sort. Bounded by the size
        -- of the user's company history rather than the team: each history
        -- row looks up its company. As a plain join, a generic plan that
        -- expects a small team and a long history reads and sorts the whole
        -- team for a merge join instead. The LIMIT keeps the lookup per row;
        -- ids are unique, so it drops nothing. Keep team/visibility outside
        -- that limit: stale team estimates otherwise choose a team scan for
        -- every history row instead of seeking its id.
        (
            SELECT *
            FROM (
                SELECT
                    c.id, c.team_id, c.custom_name, c.custom_logo_file_id, c.email_sync, c.hidden,
                    c.visibility, c.first_interaction, c.last_interaction,
                    CASE $4
                        WHEN 'created_at' THEN c.first_interaction
                        WHEN 'updated_at' THEN c.last_interaction
                        ELSE uh."updatedAt"::timestamptz
                    END AS sort_ts,
                    uh."updatedAt"::timestamptz AS viewed_at
                FROM "UserHistory" uh
                CROSS JOIN LATERAL (
                    SELECT
                        c.id, c.team_id, c.custom_name, c.custom_logo_file_id, c.email_sync, c.hidden,
                        c.visibility, c.user_id, c.first_interaction, c.last_interaction
                    FROM crm_companies c
                    WHERE c.id::text = uh."itemId"
                    LIMIT 1
                ) c
                WHERE cardinality($2::uuid[]) = 0
                  AND c.team_id = $1
                  AND (c.visibility = 'team' OR c.user_id = $10)
                  AND c.hidden = COALESCE($5::bool, FALSE)
                  AND ($9::text IS NULL
                       OR STRPOS(LOWER(c.custom_name), LOWER($9::text)) > 0
                       OR EXISTS (
                           SELECT 1 FROM crm_domains d
                           LEFT JOIN crm_domain_directory dd
                               ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                           WHERE d.company_id = c.id
                             AND (STRPOS(LOWER(d.domain), LOWER($9::text)) > 0
                                  OR STRPOS(LOWER(dd.name), LOWER($9::text)) > 0)))
                  AND uh."userId" = $8
                  AND uh."itemType" = 'crm_company'
            ) viewed
            WHERE $6::timestamptz IS NULL OR (sort_ts, id::text) < ($6, $7)
            ORDER BY sort_ts DESC NULLS LAST, id DESC
            LIMIT $3
        )
        UNION ALL
        -- The remaining branches read unviewed companies. NOT IN rather than
        -- NOT EXISTS: "itemId" is NOT NULL, so they are equivalent, and NOT IN
        -- is planned as one hashed lookup of the user's history instead of a
        -- scan of it per company.
        --
        -- The seek bound repeats the keyset's leading column so the index
        -- scan starts at the cursor. Both interaction columns are NOT NULL,
        -- so it drops no rows; the row comparison stays exact.
        --
        -- Unviewed companies sort by last_interaction under viewed_updated too.
        (
            SELECT
                c.id, c.team_id, c.custom_name, c.custom_logo_file_id, c.email_sync, c.hidden,
                c.visibility, c.first_interaction, c.last_interaction,
                c.last_interaction,
                NULL::timestamptz
            FROM crm_companies c
            WHERE cardinality($2::uuid[]) = 0
              AND $4 IN ('updated_at', 'viewed_updated')
              AND c.team_id = $1
              AND (c.visibility = 'team' OR c.user_id = $10)
              AND c.hidden = COALESCE($5::bool, FALSE)
              AND ($9::text IS NULL
                   OR STRPOS(LOWER(c.custom_name), LOWER($9::text)) > 0
                   OR EXISTS (
                       SELECT 1 FROM crm_domains d
                       LEFT JOIN crm_domain_directory dd
                           ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                       WHERE d.company_id = c.id
                         AND (STRPOS(LOWER(d.domain), LOWER($9::text)) > 0
                              OR STRPOS(LOWER(dd.name), LOWER($9::text)) > 0)))
              AND c.last_interaction <= COALESCE($6::timestamptz, 'infinity')
              AND ($6::timestamptz IS NULL OR (c.last_interaction, c.id::text) < ($6, $7))
              AND c.id::text NOT IN (
                  SELECT uh."itemId" FROM "UserHistory" uh
                  WHERE uh."userId" = $8
                    AND uh."itemType" = 'crm_company'
              )
            ORDER BY c.last_interaction DESC NULLS LAST, c.id DESC
            LIMIT $3
        )
        UNION ALL
        (
            SELECT
                c.id, c.team_id, c.custom_name, c.custom_logo_file_id, c.email_sync, c.hidden,
                c.visibility, c.first_interaction, c.last_interaction,
                c.first_interaction,
                NULL::timestamptz
            FROM crm_companies c
            WHERE cardinality($2::uuid[]) = 0
              AND $4 = 'created_at'
              AND c.team_id = $1
              AND (c.visibility = 'team' OR c.user_id = $10)
              AND c.hidden = COALESCE($5::bool, FALSE)
              AND ($9::text IS NULL
                   OR STRPOS(LOWER(c.custom_name), LOWER($9::text)) > 0
                   OR EXISTS (
                       SELECT 1 FROM crm_domains d
                       LEFT JOIN crm_domain_directory dd
                           ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                       WHERE d.company_id = c.id
                         AND (STRPOS(LOWER(d.domain), LOWER($9::text)) > 0
                              OR STRPOS(LOWER(dd.name), LOWER($9::text)) > 0)))
              AND c.first_interaction <= COALESCE($6::timestamptz, 'infinity')
              AND ($6::timestamptz IS NULL OR (c.first_interaction, c.id::text) < ($6, $7))
              AND c.id::text NOT IN (
                  SELECT uh."itemId" FROM "UserHistory" uh
                  WHERE uh."userId" = $8
                    AND uh."itemType" = 'crm_company'
              )
            ORDER BY c.first_interaction DESC NULLS LAST, c.id DESC
            LIMIT $3
        )
        UNION ALL
        -- Unviewed companies sort as NULL under viewed_at. NULL never passes a
        -- cursor, so they only appear on a first page.
        (
            SELECT
                c.id, c.team_id, c.custom_name, c.custom_logo_file_id, c.email_sync, c.hidden,
                c.visibility, c.first_interaction, c.last_interaction,
                NULL::timestamptz,
                NULL::timestamptz
            FROM crm_companies c
            WHERE cardinality($2::uuid[]) = 0
              AND $4 = 'viewed_at'
              AND $6::timestamptz IS NULL
              AND c.team_id = $1
              AND (c.visibility = 'team' OR c.user_id = $10)
              AND c.hidden = COALESCE($5::bool, FALSE)
              AND ($9::text IS NULL
                   OR STRPOS(LOWER(c.custom_name), LOWER($9::text)) > 0
                   OR EXISTS (
                       SELECT 1 FROM crm_domains d
                       LEFT JOIN crm_domain_directory dd
                           ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                       WHERE d.company_id = c.id
                         AND (STRPOS(LOWER(d.domain), LOWER($9::text)) > 0
                              OR STRPOS(LOWER(dd.name), LOWER($9::text)) > 0)))
              AND c.id::text NOT IN (
                  SELECT uh."itemId" FROM "UserHistory" uh
                  WHERE uh."userId" = $8
                    AND uh."itemType" = 'crm_company'
              )
            ORDER BY c.id DESC
            LIMIT $3
        )
    ) candidates
    -- Keyset seek (NULL = first page): keep only rows that sort strictly
      -- after the cursor.
    WHERE ($6::timestamptz IS NULL OR (sort_ts, id::text) < ($6, $7))
    ORDER BY sort_ts DESC NULLS LAST, id DESC
    LIMIT $3
)
SELECT
    lc.id                AS "company_id!",
    lc.custom_logo_file_id AS "custom_logo_file_id?",
    lc.team_id           AS "company_team_id!",
    lc.email_sync        AS "company_email_sync!",
    lc.hidden            AS "company_hidden!",
    lc.visibility = 'private' AS "company_private!",
    lc.first_interaction AS "company_created_at!",
    lc.last_interaction  AS "company_updated_at!",
    d.id                 AS "domain_id?",
    d.domain             AS "domain?",
    d.created_at         AS "domain_created_at?",
    COALESCE(lc.custom_name, dd.name) AS "display_name?",
    dd.description       AS "dir_description?",
    dd.icon_url          AS "dir_icon_url?",
    lc.viewed_at         AS "viewed_at?"
FROM limited_companies lc
LEFT JOIN crm_domains d ON d.company_id = lc.id
LEFT JOIN crm_domain_directory dd
    ON LOWER(dd.domain) = LOWER(d.domain)
ORDER BY
    lc.sort_ts DESC NULLS LAST,
    lc.id DESC,
    d.created_at ASC NULLS LAST,
    d.id ASC
