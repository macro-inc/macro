                  AND (
                      ({thread}.link_id IN (SELECT link_id FROM hidden_veto)) IS NOT TRUE
                      OR NOT EXISTS (
                          SELECT 1 FROM email_messages pm
                          WHERE pm.thread_id = {thread}.id
                            AND (
                                (pm.from_contact_id IN (SELECT contact_id FROM hidden_veto)) IS TRUE
                                OR EXISTS (
                                    SELECT 1 FROM email_message_recipients pr
                                    WHERE pr.message_id = pm.id
                                      AND (pr.contact_id IN (SELECT contact_id FROM hidden_veto)) IS TRUE
                                )
                            )
                      )
                  )
