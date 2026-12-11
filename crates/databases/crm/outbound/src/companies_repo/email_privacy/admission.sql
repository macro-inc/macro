SELECT EXISTS (
    SELECT 1 FROM email_links l
    -- Resolve the mailbox first; stale plans must not walk its whole team.
    JOIN LATERAL (
        SELECT user_id, owner_kind, enabled, selected_enabled, consent_incarnation, mode, policy_version
        FROM crm_email_consent
        WHERE team_id = $1 AND link_id = l.id AND user_id = l.macro_id
        OFFSET 0
    ) c ON TRUE
    WHERE l.id = $2 AND l.deleting_at IS NULL
      AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth
      AND (c.enabled OR c.selected_enabled)
      AND (
          (c.owner_kind = 'member' AND EXISTS (
              SELECT 1 FROM team_user member
              WHERE member.user_id = l.macro_id AND member.team_id = $1
          ))
          OR (
              c.owner_kind = 'shared'
              AND EXISTS (
                  SELECT 1 FROM promoted_shared_mailboxes p
                  WHERE p.macro_id = l.macro_id
              )
              AND EXISTS (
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
          )
      )
      AND (NOT $4::boolean OR (
          c.consent_incarnation IS NOT DISTINCT FROM $5
          AND (($5::uuid IS NULL AND c.mode = 'all' AND c.enabled)
               OR c.policy_version = $6)
      ))
      AND NOT crm_email_address_private($1, $3)
      AND NOT crm_email_domain_blocked($1, c.user_id, split_part($3, '@', 2))
      AND NOT EXISTS (
          SELECT 1 FROM email_links own
          WHERE own.macro_id = l.macro_id
            AND own.deleting_at IS NULL
            AND own.disconnect_requested_at IS NULL
            AND (own.is_primary OR NOT own.needs_reauth)
            AND (
                lower(own.email_address) = $3
                OR (
                    $7::boolean
                    AND lower(split_part(own.email_address, '@', 2)) = split_part($3, '@', 2)
                    AND (
                        own.id = l.id
                        OR own.is_primary
                        OR EXISTS (
                            SELECT 1 FROM crm_email_consent c_own
                            WHERE c_own.team_id = $1 AND c_own.link_id = own.id
                              AND (c_own.enabled OR c_own.selected_enabled)
                        )
                    )
                )
            )
      )
) AS "admitted!"
