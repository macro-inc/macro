-- Requested IDs drive every lookup; access is the full CRM record-read policy.
SELECT requested.id AS "id!", c.last_interaction AS "last_interaction!"
FROM (SELECT DISTINCT id FROM unnest($2::uuid[]) AS ids(id)) requested
LEFT JOIN crm_company_aliases alias ON alias.retired_id = requested.id
CROSS JOIN LATERAL (
    SELECT team_id, user_id, visibility, hidden, last_interaction
    FROM crm_companies
    WHERE id = COALESCE(alias.company_id, requested.id)
    OFFSET 0
) c
JOIN team_user member ON member.team_id = c.team_id AND member.user_id = $1
WHERE (member.crm_access OR member.team_role <> 'member')
  AND (NOT c.hidden OR member.team_role <> 'member')
  AND (c.visibility = 'team' OR c.user_id = $1)
