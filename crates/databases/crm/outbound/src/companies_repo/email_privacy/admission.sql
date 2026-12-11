SELECT EXISTS (
    SELECT 1 FROM email_links l
    -- Resolve the mailbox first; stale plans must not walk its whole team.
    JOIN LATERAL (
        SELECT user_id, owner_kind, enabled, selected_enabled, consent_incarnation, mode,
               policy_version, active_rule_revision
        FROM crm_email_consent
        WHERE team_id = $1 AND link_id = l.id AND user_id = l.macro_id
        OFFSET 0
    ) c ON TRUE
    CROSS JOIN LATERAL (
        SELECT CASE
            WHEN c.mode <> 'selected' THEN FALSE
            WHEN c.owner_kind = 'shared' THEN EXISTS (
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
                      AND tu.team_role IN ('owner', 'admin')
                    OFFSET 0
                ) tu ON TRUE
            )
            ELSE EXISTS (
                SELECT 1 FROM team_user tu
                WHERE tu.user_id = l.macro_id AND tu.team_id = $1
                  AND tu.team_role IN ('owner', 'admin')
            )
        END AS sees_hidden
    ) v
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
      -- A selected mailbox shares whole matching threads, but makes records only
      -- for what it selected: the address itself, a selected contact's address,
      -- or a selected domain or company domain (and their subdomains). Hidden
      -- sources count only for a role that sees them, as in interactions.sql.
      AND (
          c.mode = 'all'
          OR EXISTS (
              SELECT 1 FROM crm_email_rule_addresses r
              WHERE r.team_id = $1 AND r.user_id = c.user_id
                AND r.revision = c.active_rule_revision AND r.address = $3
          )
          OR EXISTS (
              SELECT 1
              FROM (
                  SELECT contact_id FROM crm_contact_emails
                  WHERE team_id = $1 AND email = $3 OFFSET 0
              ) ce
              JOIN LATERAL (
                  SELECT 1 FROM crm_email_rule_contacts r
                  WHERE r.team_id = $1 AND r.user_id = c.user_id
                    AND r.revision = c.active_rule_revision AND r.contact_id = ce.contact_id
                  OFFSET 0
              ) r ON TRUE
              JOIN LATERAL (
                  SELECT company_id, hidden FROM crm_contacts
                  WHERE id = ce.contact_id AND team_id = $1 OFFSET 0
              ) ct ON TRUE
              LEFT JOIN LATERAL (
                  SELECT team_id, hidden FROM crm_companies
                  WHERE id = ct.company_id OFFSET 0
              ) co ON TRUE
              WHERE (NOT ct.hidden OR v.sees_hidden)
                AND (ct.company_id IS NULL
                     OR (co.team_id = $1 AND (NOT co.hidden OR v.sees_hidden)))
          )
          OR EXISTS (
              SELECT 1
              FROM (
                  SELECT lower(split_part($3, '@', 2)) AS suffix
                  UNION
                  SELECT substr(lower(split_part($3, '@', 2)), i + 1)
                  FROM generate_series(1, length(lower(split_part($3, '@', 2)))) i
                  WHERE substr(lower(split_part($3, '@', 2)), i, 1) = '.'
              ) s
              WHERE EXISTS (
                  SELECT 1 FROM crm_email_rule_domains r
                  WHERE r.team_id = $1 AND r.user_id = c.user_id
                    AND r.revision = c.active_rule_revision AND r.domain = s.suffix
              ) OR EXISTS (
                  SELECT 1
                  FROM (
                      SELECT company_id FROM crm_domains
                      WHERE team_id = $1 AND lower(domain) = s.suffix
                      OFFSET 0
                  ) d
                  JOIN LATERAL (
                      SELECT 1 FROM crm_email_rule_companies r
                      WHERE r.team_id = $1 AND r.user_id = c.user_id
                        AND r.revision = c.active_rule_revision AND r.company_id = d.company_id
                      OFFSET 0
                  ) r ON TRUE
                  JOIN LATERAL (
                      SELECT hidden FROM crm_companies
                      WHERE id = d.company_id AND team_id = $1 OFFSET 0
                  ) co ON TRUE
                  WHERE NOT co.hidden OR v.sees_hidden
              )
          )
      )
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
