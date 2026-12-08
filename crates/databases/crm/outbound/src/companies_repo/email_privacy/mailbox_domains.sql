-- Keep eligibility aligned with lock_mailbox_domains.sql; settings never lock mailboxes.
SELECT mailbox.domain AS "domain!", (member.user_id = $2) AS "is_caller!"
FROM team_user member
JOIN LATERAL (
    SELECT lower(split_part(l.email_address, '@', 2)) AS domain
    FROM email_links l
    WHERE l.macro_id = member.user_id
      AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL
      AND NOT l.needs_reauth
      AND (
          l.is_primary
          OR EXISTS (
              SELECT 1 FROM crm_email_consent c
              WHERE c.team_id = $1 AND c.link_id = l.id
                AND c.user_id = member.user_id AND c.owner_kind = 'member'
                AND (c.enabled OR c.selected_enabled)
          )
      )
    OFFSET 0
) mailbox ON TRUE
WHERE member.team_id = $1
UNION ALL
SELECT lower(split_part(l.email_address, '@', 2)) AS "domain!", FALSE AS "is_caller!"
FROM crm_email_consent c
JOIN email_links l
  ON l.id = c.link_id AND l.macro_id = c.user_id
 AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL
 AND NOT l.needs_reauth
JOIN promoted_shared_mailboxes p ON p.macro_id = l.macro_id
WHERE c.team_id = $1 AND c.owner_kind = 'shared'
  AND (c.enabled OR c.selected_enabled)
  AND EXISTS (
      SELECT 1 FROM macro_user_links mul
      JOIN team_user tu ON tu.team_id = $1 AND tu.user_id = mul.primary_macro_id
      WHERE mul.link_id = l.id AND mul.child_macro_id = l.macro_id
  )
