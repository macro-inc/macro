                          )
                          SELECT 1
                          FROM crm_veto_reader vr
                          CROSS JOIN LATERAL (
                              SELECT tl.id, tl.macro_id,
                                     lower(tl.email_address) AS owner_email,
                                     lower(split_part(tl.email_address, '@', 2)) AS owner_domain
                              FROM email_links tl
                              WHERE tl.id = {thread}.link_id
                              OFFSET 0
                          ) tl
                          WHERE NOT EXISTS (
                              SELECT 1
                              FROM crm_veto_participants participant
                              WHERE (participant.address IN (SELECT email FROM hidden_veto_addresses)) IS TRUE
                          )
                            AND EXISTS (
                                SELECT 1
                                FROM crm_veto_participants ep
                                WHERE NOT ep.is_draft
                                  AND ep.domain <> vr.domain
                                  AND ep.address <> tl.owner_email
                                  AND (
                                      crm_is_personal_email_domain(tl.owner_domain)
                                      OR ep.domain <> tl.owner_domain
                                  )
                                  AND NOT EXISTS (
                                      SELECT 1
                                      FROM (
                                          SELECT own.id, own.is_primary,
                                                 lower(own.email_address) AS own_email,
                                                 lower(split_part(own.email_address, '@', 2)) AS own_domain
                                          FROM email_links own
                                          WHERE own.macro_id = tl.macro_id
                                            AND own.deleting_at IS NULL
                                            AND own.disconnect_requested_at IS NULL
                                            AND (own.is_primary OR NOT own.needs_reauth)
                                          OFFSET 0
                                      ) own
                                      WHERE own.own_email = ep.address
                                         OR (
                                             NOT crm_is_personal_email_domain(own.own_domain)
                                             AND own.own_domain = ep.domain
                                             AND (
                                                 own.id = tl.id
                                                 OR own.is_primary
                                                 OR EXISTS (
                                                     SELECT 1
                                                     FROM crm_email_consent c_own
                                                     WHERE c_own.team_id = vr.team_id
                                                       AND c_own.link_id = own.id
                                                       AND (c_own.enabled OR c_own.selected_enabled)
                                                 )
                                             )
                                         )
                                  )
                            )
                      )
                  )
