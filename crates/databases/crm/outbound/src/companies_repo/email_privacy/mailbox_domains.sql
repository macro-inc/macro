-- Keep eligibility aligned with lock_mailbox_domains.sql; settings never lock mailboxes.
SELECT mailbox.domain AS "domain!", (member.user_id = $2) AS "is_caller!"
FROM (
    SELECT user_id FROM team_user
    WHERE team_id = $1
    OFFSET 0
) member
JOIN LATERAL (
    SELECT l.id, l.is_primary, lower(split_part(l.email_address, '@', 2)) AS domain
    FROM email_links l
    WHERE l.macro_id = member.user_id
      AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL
      AND NOT l.needs_reauth
    OFFSET 0
) mailbox ON TRUE
LEFT JOIN LATERAL (
    SELECT c.link_id
    FROM crm_email_consent c
    WHERE NOT mailbox.is_primary
      AND c.team_id = $1 AND c.link_id = mailbox.id
      AND c.user_id = member.user_id AND c.owner_kind = 'member'
      AND (c.enabled OR c.selected_enabled)
    OFFSET 0
) secondary_consent ON TRUE
WHERE mailbox.is_primary OR secondary_consent.link_id IS NOT NULL
UNION ALL
SELECT lower(split_part(l.email_address, '@', 2)) AS "domain!", FALSE AS "is_caller!"
FROM (
    SELECT link_id, user_id
    FROM crm_email_consent
    WHERE team_id = $1 AND owner_kind = 'shared'
      AND (enabled OR selected_enabled)
    OFFSET 0
) c
CROSS JOIN LATERAL (
    SELECT l.id, l.macro_id, l.email_address
    FROM email_links l
    JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
    WHERE l.id = c.link_id AND l.macro_id = c.user_id
      AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL
      AND NOT l.needs_reauth
    OFFSET 0
) l
WHERE EXISTS (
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
