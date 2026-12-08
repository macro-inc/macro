-- Keep eligibility aligned with mailbox_domains.sql; only exclusion writes lock rows.
-- Locks member primaries and actively-sharing secondaries in member -> email_links -> consent order.
SELECT mailbox.domain AS "domain!",
       COALESCE(member.user_id = $2, FALSE) AS "is_caller!"
FROM team_user member
JOIN LATERAL (
    SELECT l.id, l.is_primary, lower(split_part(l.email_address, '@', 2)) AS domain
    FROM email_links l
    WHERE l.macro_id = member.user_id
      AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL
      AND NOT l.needs_reauth
    OFFSET 0 FOR SHARE
) mailbox ON TRUE
LEFT JOIN LATERAL (
    SELECT c.link_id
    FROM crm_email_consent c
    WHERE NOT mailbox.is_primary
      AND c.team_id = $1 AND c.link_id = mailbox.id
      AND c.user_id = member.user_id AND c.owner_kind = 'member'
      AND (c.enabled OR c.selected_enabled)
    OFFSET 0 FOR SHARE
) secondary_consent ON TRUE
WHERE member.team_id = $1
  AND (NOT $3 OR member.user_id = $2)
  AND (mailbox.is_primary OR secondary_consent.link_id IS NOT NULL)
FOR KEY SHARE OF member
