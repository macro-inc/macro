WITH parent_links AS MATERIALIZED (
    SELECT DISTINCT source.link_id
    FROM (
        SELECT id FROM crm_contacts WHERE company_id = $1 ORDER BY id OFFSET 0
    ) ct
    CROSS JOIN LATERAL (
        SELECT link_id FROM crm_contact_sources WHERE contact_id = ct.id OFFSET 0
    ) source
)
SELECT
    (c.visibility = 'private') AS "private!",
    COALESCE(c.user_id = $2, false) AS "is_owner!",
    COALESCE(c.created_by = $2, false) AS "is_creator!",
    EXISTS (
        SELECT 1 FROM parent_links p JOIN email_links link ON link.id = p.link_id
        WHERE link.macro_id = $2
    ) AS "own_mail!",
    EXISTS (
        SELECT 1 FROM parent_links p JOIN email_links link ON link.id = p.link_id
        WHERE link.macro_id <> $2
    ) AS "other_mail!",
    false AS "inherited_private!",
    EXISTS (
        SELECT 1 FROM crm_contacts ct WHERE ct.company_id = c.id
            AND ct.visibility = 'private' AND ct.user_id <> $2
    ) AS "other_private_child!"
FROM (
    SELECT id, team_id, visibility, user_id, created_by, hidden
    FROM crm_companies WHERE id = $1 OFFSET 0
) c
JOIN team_user viewer ON viewer.team_id = c.team_id AND viewer.user_id = $2
WHERE c.team_id = $3
    AND (viewer.crm_access OR viewer.team_role <> 'member')
    AND (NOT c.hidden OR viewer.team_role <> 'member')
    AND (c.visibility = 'team' OR c.user_id = $2)
