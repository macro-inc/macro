SELECT
    (ct.visibility = 'private') AS "private!",
    COALESCE(ct.user_id = $2, false) AS "is_owner!",
    COALESCE(ct.created_by = $2, false) AS "is_creator!",
    EXISTS (
        SELECT 1 FROM crm_contact_sources source
        JOIN email_links link ON link.id = source.link_id
        WHERE source.contact_id = ct.id AND link.macro_id = $2
    ) AS "own_mail!",
    EXISTS (
        SELECT 1 FROM crm_contact_sources source
        JOIN email_links link ON link.id = source.link_id
        WHERE source.contact_id = ct.id AND link.macro_id <> $2
    ) AS "other_mail!",
    (c.visibility = 'private') IS TRUE AS "inherited_private!",
    false AS "other_private_child!"
FROM (
    SELECT id, team_id, company_id, visibility, user_id, created_by, hidden
    FROM crm_contacts WHERE id = $1 OFFSET 0
) ct
LEFT JOIN crm_companies c ON c.id = ct.company_id
JOIN team_user viewer ON viewer.team_id = ct.team_id AND viewer.user_id = $2
WHERE ct.team_id = $3
    AND (viewer.crm_access OR viewer.team_role <> 'member')
    AND (viewer.team_role <> 'member' OR (NOT ct.hidden AND c.hidden IS NOT TRUE))
    AND (ct.visibility = 'team' OR ct.user_id = $2)
    AND (c.id IS NULL OR c.visibility = 'team' OR c.user_id = $2)
