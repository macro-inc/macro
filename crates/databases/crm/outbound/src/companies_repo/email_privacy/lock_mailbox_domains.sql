-- Keep eligibility aligned with mailbox_domains.sql; only exclusion writes lock rows.
-- Caller holds lock_email_privacy(team, true). Locks in strict order:
--   team_user (FOR KEY SHARE) -> email_links (FOR SHARE) -> crm_email_consent (FOR SHARE)
-- matching DELETE FROM team_user (team_user -> consent cascade) and email_links trigger
-- (email_links -> consent), and locking only primaries plus actively-sharing secondaries.
WITH locked_members AS MATERIALIZED (
    SELECT user_id
    FROM team_user
    WHERE team_id = $1 AND (NOT $3 OR user_id = $2)
    ORDER BY user_id
    OFFSET 0
    FOR KEY SHARE
),
active_secondary_links AS MATERIALIZED (
    -- Under lock_email_privacy(team, true), no concurrent writer can enable a
    -- secondary mailbox while we read the currently active set unlocked first.
    SELECT c.link_id, c.user_id
    FROM locked_members m
    JOIN LATERAL (
        SELECT link_id, user_id
        FROM crm_email_consent
        WHERE team_id = $1 AND owner_kind = 'member'
          AND member_user_id = m.user_id AND user_id = m.user_id
          AND (enabled OR selected_enabled)
        OFFSET 0
    ) c ON TRUE
)
SELECT mailbox.domain AS "domain!",
       COALESCE(member.user_id = $2, FALSE) AS "is_caller!"
FROM locked_members member
JOIN LATERAL (
    SELECT l.id, l.is_primary, lower(split_part(l.email_address, '@', 2)) AS domain
    FROM email_links l
    WHERE l.macro_id = member.user_id
      AND l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL
      AND NOT l.needs_reauth
      AND (
          l.is_primary
          OR l.id IN (
              SELECT asl.link_id FROM active_secondary_links asl
              WHERE asl.user_id = member.user_id
          )
      )
    ORDER BY l.id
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
WHERE mailbox.is_primary OR secondary_consent.link_id IS NOT NULL
