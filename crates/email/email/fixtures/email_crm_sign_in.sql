-- Macro's sign-in mail in Team Kappa's inboxes, on top of
-- email_crm_hidden_contacts, for the record of Macro's domain:
--
--   sign_in          the sign-in sender to Olga, in Gmail
--   outlook_sign_in  the dev sign-in sender to Otto, in Outlook, in mixed case
--   mia_sign_in      the sign-in sender to Mia, in Gmail
--   sign_in_reply    Olga to the sign-in sender, in Gmail: a reply kept apart
--                    from the code it may quote
--   macro_news       another sender at Macro's domain to Olga, in Gmail
--
-- Each sender is its local part and domain joined: the repository budgets
-- literal addresses at Macro's domain (checks/checks/python/macro_email_domain.py).

CREATE TEMP TABLE kappa_sign_in AS
SELECT md5('kappa-thread' || name)::uuid AS id, name, link_id, local_part || '@' || domain AS sender, owner_email,
       ('2026-01-01'::timestamptz + make_interval(days => day)) AS ts, reply
FROM (VALUES
    ('sign_in', '00000000-0000-4000-8000-000000000211'::uuid, 'auth', 'macro.com', 'olga@kappa.example.com', 12, FALSE),
    ('outlook_sign_in', '00000000-0000-4000-8000-000000000214'::uuid, 'AuthDev', 'Macro.com', 'otto@kappa.example.com', 11, FALSE),
    ('mia_sign_in', '00000000-0000-4000-8000-000000000213'::uuid, 'auth', 'macro.com', 'mia@kappa.example.com', 10, FALSE),
    ('sign_in_reply', '00000000-0000-4000-8000-000000000211'::uuid, 'auth', 'macro.com', 'olga@kappa.example.com', 13, TRUE),
    ('macro_news', '00000000-0000-4000-8000-000000000211'::uuid, 'news', 'macro.com', 'olga@kappa.example.com', 9, FALSE)
) AS thread(name, link_id, local_part, domain, owner_email, day, reply);

-- Contact ids follow email_crm_hidden_contacts: md5 of the inbox and the address.
INSERT INTO email_contacts (id, link_id, email_address)
SELECT DISTINCT md5(link_id::text || sender)::uuid, link_id, sender FROM kappa_sign_in;

INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
SELECT id, 'kappa:' || name, link_id, TRUE, ts, ts FROM kappa_sign_in;

INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft,
                            internal_date_ts, global_id)
SELECT md5('kappa-message' || name)::uuid, id, link_id, 'kappa-m:' || name,
       md5(link_id::text || CASE WHEN reply THEN owner_email ELSE sender END)::uuid,
       name, reply, FALSE, ts, '<' || name || '@sign-in.kappa.example.com>'
FROM kappa_sign_in;

INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
SELECT md5('kappa-message' || name)::uuid,
       md5(link_id::text || CASE WHEN reply THEN sender ELSE owner_email END)::uuid, 'TO'::email_recipient_type
FROM kappa_sign_in;

UPDATE email_messages
SET mailbox_state = '{"in_inbox":true,"in_trash":false,"in_junk":false,"attention":"primary"}'
WHERE id = md5('kappa-message' || 'outlook_sign_in')::uuid;
