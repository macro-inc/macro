)
                      OR NOT EXISTS (
                          SELECT 1 FROM (
                              SELECT lower(pc.email_address) AS address,
                                     lower(split_part(pc.email_address, '@', 2)) AS domain
                              FROM email_messages pm
                              JOIN email_contacts pc ON pc.id = pm.from_contact_id
                              WHERE pm.thread_id = {thread}.id
                              UNION
                              SELECT lower(pc.email_address),
                                     lower(split_part(pc.email_address, '@', 2))
                              FROM email_messages pm
                              JOIN email_message_recipients pr ON pr.message_id = pm.id
                              JOIN email_contacts pc ON pc.id = pr.contact_id
                              WHERE pm.thread_id = {thread}.id
                          ) participant
                          WHERE (participant.address IN (SELECT email FROM hidden_veto_addresses)) IS TRUE
                             OR (
                                 participant.domain <> 