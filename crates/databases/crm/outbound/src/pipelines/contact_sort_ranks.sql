-- Requested IDs drive every lookup by primary key; unreadable and unnamed
-- contacts are omitted so callers sort them last without exposing names.
WITH named AS (
    SELECT
        requested.id,
        lower(COALESCE(
            NULLIF(BTRIM(ct.name), ''),
            NULLIF(BTRIM(ct.email), '')
        )) COLLATE "und-x-icu" AS sort_name
    FROM (
        SELECT
            ids.id,
            (
                SELECT a.contact_id
                FROM crm_contact_aliases a
                WHERE a.retired_id = ids.id
            ) AS merged_into
        FROM (SELECT DISTINCT id FROM unnest($2::uuid[]) AS ids(id)) ids
        OFFSET 0
    ) requested
    CROSS JOIN LATERAL (
        SELECT id, team_id, company_id, user_id, visibility, name, email, hidden
        FROM crm_contacts
        WHERE id = COALESCE(requested.merged_into, requested.id)
        OFFSET 0
    ) ct
    JOIN (
        SELECT team_id, team_role, crm_access
        FROM team_user
        WHERE user_id = $1
        OFFSET 0
    ) member
        ON member.team_id = ct.team_id
    LEFT JOIN LATERAL (
        SELECT id, user_id, visibility, hidden
        FROM crm_companies
        WHERE id = ct.company_id
        OFFSET 0
    ) co ON ct.company_id IS NOT NULL
    WHERE (NOT (ct.hidden OR co.hidden IS TRUE) OR member.team_role <> 'member')
      AND (ct.visibility = 'team' OR ct.user_id = $1)
      AND (co.id IS NULL OR co.visibility = 'team' OR co.user_id = $1)
      AND (
          (ct.visibility = 'team' AND (co.id IS NULL OR co.visibility = 'team'))
          OR member.crm_access OR member.team_role <> 'member'
      )
)
SELECT
    id AS "id!",
    DENSE_RANK() OVER (ORDER BY sort_name ASC) AS "rank!"
FROM named
WHERE sort_name IS NOT NULL
