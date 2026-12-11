)
                      OR EXISTS (
                          WITH crm_veto_participants AS MATERIALIZED (
                              SELECT lower(pc.email_address) AS address,
                                     lower(split_part(pc.email_address, '@', 2)) AS domain,
                                     pm.is_draft
                              FROM email_messages pm
                              JOIN email_contacts pc ON pc.id = pm.from_contact_id
                              WHERE pm.thread_id = {thread}.id
                              UNION
                              SELECT lower(pc.email_address),
                                     lower(split_part(pc.email_address, '@', 2)),
                                     pm.is_draft
                              FROM email_messages pm
                              JOIN email_message_recipients pr ON pr.message_id = pm.id
                              JOIN email_contacts pc ON pc.id = pr.contact_id
                              WHERE pm.thread_id = {thread}.id
                          ),
                          crm_veto_reader AS MATERIALIZED (
                              SELECT 
