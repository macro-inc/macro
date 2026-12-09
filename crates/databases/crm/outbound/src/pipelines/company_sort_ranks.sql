-- Requested IDs drive every lookup by primary key; unreadable and unnamed
-- companies are omitted so callers sort them last without exposing names.
WITH named AS (
    SELECT
        requested.id,
        lower(COALESCE(
            NULLIF(BTRIM(c.custom_name), ''),
            NULLIF(BTRIM(directory.name), ''),
            NULLIF(BTRIM(primary_domain.domain), '')
        )) COLLATE "und-x-icu" AS sort_name
    FROM (
        SELECT
            ids.id,
            (
                SELECT a.company_id
                FROM crm_company_aliases a
                WHERE a.retired_id = ids.id
            ) AS merged_into
        FROM (SELECT DISTINCT id FROM unnest($2::uuid[]) AS ids(id)) ids
        OFFSET 0
    ) requested
    CROSS JOIN LATERAL (
        SELECT id, team_id, user_id, visibility, custom_name, hidden
        FROM crm_companies
        WHERE id = COALESCE(requested.merged_into, requested.id)
        OFFSET 0
    ) c
    JOIN (
        SELECT team_id, team_role, crm_access
        FROM team_user
        WHERE user_id = $1
        OFFSET 0
    ) member
        ON member.team_id = c.team_id
    LEFT JOIN LATERAL (
        SELECT d.domain
        FROM crm_domains d
        WHERE d.company_id = c.id
        ORDER BY d.created_at, d.id
        LIMIT 1
    ) primary_domain ON TRUE
    LEFT JOIN LATERAL (
        SELECT dd.name
        FROM crm_domain_directory dd
        WHERE NULLIF(BTRIM(c.custom_name), '') IS NULL
          AND LOWER(dd.domain) = LOWER(primary_domain.domain)
        LIMIT 1
    ) directory ON TRUE
    WHERE (NOT c.hidden OR member.team_role <> 'member')
      AND (c.visibility = 'team' OR c.user_id = $1)
      AND (c.visibility = 'team' OR member.crm_access OR member.team_role <> 'member')
)
SELECT
    id AS "id!",
    DENSE_RANK() OVER (ORDER BY sort_name ASC) AS "rank!"
FROM named
WHERE sort_name IS NOT NULL
