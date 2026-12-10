)
                      OR (
                          EXISTS (
                              SELECT 1 FROM email_messages pm
                              JOIN email_contacts pc ON pc.id = pm.from_contact_id
                              WHERE pm.thread_id = {thread}.id AND NOT pm.is_draft
                                AND split_part(lower(pc.email_address), '@', 2)
                                    <> (SELECT domain FROM hidden_veto_reader)
                              UNION ALL
                              SELECT 1 FROM email_messages pm
                              JOIN email_message_recipients pr ON pr.message_id = pm.id
                              JOIN email_contacts pc ON pc.id = pr.contact_id
                              WHERE pm.thread_id = {thread}.id AND NOT pm.is_draft
                                AND split_part(lower(pc.email_address), '@', 2)
                                    <> (SELECT domain FROM hidden_veto_reader)
                          )
                          AND NOT EXISTS (
                              SELECT 1 FROM email_messages pm
                              JOIN email_contacts pc ON pc.id = pm.from_contact_id
                              WHERE pm.thread_id = {thread}.id
                                AND (lower(pc.email_address) IN (SELECT email FROM hidden_veto_addresses)) IS TRUE
                              UNION ALL
                              SELECT 1 FROM email_messages pm
                              JOIN email_message_recipients pr ON pr.message_id = pm.id
                              JOIN email_contacts pc ON pc.id = pr.contact_id
                              WHERE pm.thread_id = {thread}.id
                                AND (lower(pc.email_address) IN (SELECT email FROM hidden_veto_addresses)) IS TRUE
                          )
                      )
                  )
