-- Companies in the order of the name the list shows: the company's own or
-- directory name, else its primary domain, lower-cased in ICU's root
-- collation like Soup's name sort of every other item. Companies with
-- neither sort last in both directions; equal names fall back to the newest
-- interaction, then the highest id.
--
-- Most names come from the primary domain's directory entry, which no index
-- on crm_companies can order, so the name of every candidate is read before
-- the page is cut: the explicit ids when given, else the team's companies.
-- Only the page's companies join their domains and view history.
--
-- $10 keeps the candidates whose name (their own, else a domain's directory
-- name) or a domain contains it, case-insensitively, as the timestamp listing
-- does, so a search pages in name order.
WITH candidates AS (
    (
        SELECT c.id, c.custom_name, c.last_interaction
        FROM (
            -- The ID alone must choose the index, as in the timestamp
            -- listing: a team predicate inside this fence lets stale
            -- estimates scan the team for a small explicit set.
            SELECT id, team_id, hidden, visibility, user_id, custom_name, last_interaction
            FROM crm_companies
            WHERE id = ANY($2::uuid[])
            OFFSET 0
        ) c
        WHERE cardinality($2::uuid[]) > 0
          AND c.team_id = $1
          AND (c.visibility = 'team' OR c.user_id = $11)
          -- Enforce the `<= 500` SQL bound on `$5::bool IS NULL` (matching
          -- `list_companies_for_soup.sql`) while keeping all explicit-ID
          -- lookups inside the `OFFSET 0` PK fence so stale stats cannot fall
          -- back to a full-team scan with per-row linear `id = ANY($2)` checks.
          AND ((cardinality($2::uuid[]) <= 500 AND $5::bool IS NULL)
               OR c.hidden = COALESCE($5::bool, FALSE))
          AND ($10::text IS NULL
               OR STRPOS(LOWER(c.custom_name), LOWER($10::text)) > 0
               OR EXISTS (
                   SELECT 1 FROM crm_domains d
                   LEFT JOIN crm_domain_directory dd
                       ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                   WHERE d.company_id = c.id
                     AND (STRPOS(LOWER(d.domain), LOWER($10::text)) > 0
                          OR STRPOS(LOWER(dd.name), LOWER($10::text)) > 0)))
    )
    UNION ALL
    (
        SELECT c.id, c.custom_name, c.last_interaction
        FROM crm_companies c
        WHERE cardinality($2::uuid[]) = 0
          AND c.team_id = $1
          AND (c.visibility = 'team' OR c.user_id = $11)
          AND c.hidden = COALESCE($5::bool, FALSE)
          AND ($10::text IS NULL
               OR STRPOS(LOWER(c.custom_name), LOWER($10::text)) > 0
               OR EXISTS (
                   SELECT 1 FROM crm_domains d
                   LEFT JOIN crm_domain_directory dd
                       ON c.custom_name IS NULL AND LOWER(dd.domain) = LOWER(d.domain)
                   WHERE d.company_id = c.id
                     AND (STRPOS(LOWER(d.domain), LOWER($10::text)) > 0
                          OR STRPOS(LOWER(dd.name), LOWER($10::text)) > 0)))
    )
),
named AS (
    SELECT
        candidates.id,
        candidates.last_interaction,
        lower(COALESCE(
            NULLIF(BTRIM(COALESCE(candidates.custom_name, directory.name)), ''),
            primary_domain.domain
        )) COLLATE "und-x-icu" AS sort_name
    FROM candidates
    LEFT JOIN LATERAL (
        SELECT d.domain FROM crm_domains d
        WHERE d.company_id = candidates.id
        ORDER BY d.created_at, d.id
        LIMIT 1
    ) primary_domain ON TRUE
    -- One probe of the directory's domain index per company, and none for a
    -- custom name: joined plainly, a page past the first was planned as a
    -- scan of the whole directory.
    LEFT JOIN LATERAL (
        SELECT dd.name FROM crm_domain_directory dd
        WHERE candidates.custom_name IS NULL
          AND LOWER(dd.domain) = LOWER(primary_domain.domain)
        LIMIT 1
    ) directory ON TRUE
),
page AS (
    -- Keyset seek past the previous page's last row (NULL = first page). A
    -- cursor without a name sits among the unnamed companies, after every
    -- named one; a named cursor admits the unnamed rows that follow it.
    SELECT id, last_interaction, sort_name
    FROM named
    WHERE $6::timestamptz IS NULL
       OR ($8::text IS NULL AND sort_name IS NULL
           AND (last_interaction, id::text) < ($6, $7))
       OR ($8::text IS NOT NULL AND (
           sort_name IS NULL
           OR CASE WHEN $4
               THEN sort_name > lower($8::text) COLLATE "und-x-icu"
               ELSE sort_name < lower($8::text) COLLATE "und-x-icu"
           END
           OR (sort_name = lower($8::text) COLLATE "und-x-icu"
               AND (last_interaction, id::text) < ($6, $7))
       ))
    -- Only one of the two name keys is set, so each direction keeps its
    -- unnamed companies last.
    ORDER BY
        CASE WHEN $4 THEN sort_name END ASC NULLS LAST,
        CASE WHEN NOT $4 THEN sort_name END DESC NULLS LAST,
        last_interaction DESC,
        id DESC
    LIMIT $3
),
-- The page's view times, read once: either history index bounds the read by
-- the page's ids or by the viewer's company history. A per-company seek,
-- planned for the viewer's parameters, sorted their whole history for every
-- company; unmaterialized, a page estimated at one row repeated this read
-- for every company.
viewed AS MATERIALIZED (
    SELECT "itemId", "updatedAt" FROM "UserHistory"
    WHERE "userId" = $9
      AND "itemType" = 'crm_company'
      AND "itemId" = ANY (ARRAY(SELECT id::text FROM page))
)
SELECT
    c.id                 AS "company_id!",
    c.custom_logo_file_id AS "custom_logo_file_id?",
    c.team_id            AS "company_team_id!",
    c.email_sync         AS "company_email_sync!",
    c.hidden             AS "company_hidden!",
    c.visibility = 'private' AS "company_private!",
    c.first_interaction  AS "company_created_at!",
    c.last_interaction   AS "company_updated_at!",
    d.id                 AS "domain_id?",
    d.domain             AS "domain?",
    d.created_at         AS "domain_created_at?",
    COALESCE(c.custom_name, dd.name) AS "display_name?",
    dd.description       AS "dir_description?",
    dd.icon_url          AS "dir_icon_url?",
    uh."updatedAt"::timestamptz AS "viewed_at?"
FROM page
JOIN crm_companies c ON c.id = page.id
LEFT JOIN viewed uh ON uh."itemId" = c.id::text
LEFT JOIN crm_domains d ON d.company_id = c.id
LEFT JOIN crm_domain_directory dd
    ON LOWER(dd.domain) = LOWER(d.domain)
ORDER BY
    CASE WHEN $4 THEN page.sort_name END ASC NULLS LAST,
    CASE WHEN NOT $4 THEN page.sort_name END DESC NULLS LAST,
    page.last_interaction DESC,
    page.id DESC,
    d.created_at ASC,
    d.id ASC
