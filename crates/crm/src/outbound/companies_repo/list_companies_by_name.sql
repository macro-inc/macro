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
WITH candidates AS (
    (
        SELECT c.id, c.custom_name, c.last_interaction
        FROM (
            -- The ID alone must choose the index, as in the timestamp
            -- listing: a team predicate inside this fence lets stale
            -- estimates scan the team for a small explicit set.
            SELECT id, team_id, hidden, custom_name, last_interaction
            FROM crm_companies
            WHERE id = ANY($2::uuid[])
            OFFSET 0
        ) c
        WHERE cardinality($2::uuid[]) > 0
          AND c.team_id = $1
          AND c.hidden = COALESCE($5::bool, FALSE)
    )
    UNION ALL
    (
        SELECT c.id, c.custom_name, c.last_interaction
        FROM crm_companies c
        WHERE cardinality($2::uuid[]) = 0
          AND c.team_id = $1
          AND c.hidden = COALESCE($5::bool, FALSE)
    )
),
named AS (
    SELECT
        candidates.id,
        candidates.last_interaction,
        lower(COALESCE(
            NULLIF(BTRIM(COALESCE(candidates.custom_name, dd.name)), ''),
            primary_domain.domain
        )) COLLATE "und-x-icu" AS sort_name
    FROM candidates
    LEFT JOIN LATERAL (
        SELECT d.domain FROM crm_domains d
        WHERE d.company_id = candidates.id
        ORDER BY d.created_at, d.id
        LIMIT 1
    ) primary_domain ON TRUE
    LEFT JOIN crm_domain_directory dd
        ON LOWER(dd.domain) = LOWER(primary_domain.domain)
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
)
SELECT
    c.id                 AS "company_id!",
    c.team_id            AS "company_team_id!",
    c.email_sync         AS "company_email_sync!",
    c.hidden             AS "company_hidden!",
    c.first_interaction  AS "company_created_at!",
    c.last_interaction   AS "company_updated_at!",
    d.id                 AS "domain_id?",
    d.domain             AS "domain?",
    d.created_at         AS "domain_created_at?",
    COALESCE(c.custom_name, dd.name) AS "display_name?",
    dd.description       AS "dir_description?",
    uh."updatedAt"::timestamptz AS "viewed_at?"
FROM page
JOIN crm_companies c ON c.id = page.id
LEFT JOIN LATERAL (
    -- Seek one row by the full history primary key, as the timestamp
    -- listing does for explicit ids.
    SELECT "userId", "itemId", "itemType", "updatedAt"
    FROM "UserHistory"
    WHERE ("userId", "itemId", "itemType") >= ($9, c.id::text, 'crm_company')
    ORDER BY "userId", "itemId", "itemType"
    LIMIT 1
) uh ON uh."userId" = $9
    AND uh."itemId" = c.id::text
    AND uh."itemType" = 'crm_company'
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
