-- Loaded after email_crm_hidden_contacts: two conversations that Olga and Ari
-- both hold, each with a newer copy that copies Dave (the hidden contact)
-- and an older copy that does not. The copies share their first message's
-- global id, so a Team read lists one row for each conversation.
--
--   copied_cc     Olga's copy (day 9) has a later reply copying Dave; Ari's
--                 copy (day 8) has only Carol's first message.
--   copied_draft  Olga's copy (day 9) has an unsent reply copying Dave;
--                 Ari's copy (day 8) has only Carol's first message.

CREATE TEMP TABLE kappa_copy_contact AS
SELECT l.id AS link_id, a.email, md5('copy' || l.id::text || a.email)::uuid AS id
FROM email_links l
CROSS JOIN (VALUES ('olga@kappa.example.com'), ('ari@kappa.example.com'), ('carol@acme.example.com'),
                   ('dave@acme.example.com')) AS a(email)
WHERE l.id IN ('00000000-0000-4000-8000-000000000211', '00000000-0000-4000-8000-000000000212')
  AND NOT EXISTS (
      SELECT 1 FROM email_contacts ec WHERE ec.link_id = l.id AND ec.email_address = a.email
  );
INSERT INTO email_contacts (id, link_id, email_address)
SELECT id, link_id, email FROM kappa_copy_contact;

-- conversation, inbox, copy name, day, and how the newer copy copies Dave.
CREATE TEMP TABLE kappa_copy AS
SELECT md5('kappa-copy' || copy)::uuid AS id, conversation, link_id, copy,
       ('2026-01-01'::timestamptz + make_interval(days => day)) AS ts, dave
FROM (VALUES
    ('copied_cc', '00000000-0000-4000-8000-000000000211'::uuid, 'copied_cc_olga', 9, 'reply'),
    ('copied_cc', '00000000-0000-4000-8000-000000000212'::uuid, 'copied_cc_ari', 8, NULL),
    ('copied_draft', '00000000-0000-4000-8000-000000000211'::uuid, 'copied_draft_olga', 9, 'draft'),
    ('copied_draft', '00000000-0000-4000-8000-000000000212'::uuid, 'copied_draft_ari', 8, NULL)
) AS copy(conversation, link_id, copy, day, dave);

INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
SELECT id, 'kappa:' || copy, link_id, TRUE, ts, ts FROM kappa_copy;

-- Carol's first message in every copy, a day before the newest copy; then
-- the reply or draft copying Dave.
INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft,
                            internal_date_ts, global_id)
SELECT md5('kappa-copy-first' || c.copy)::uuid, c.id, c.link_id, 'kappa-m:' || c.copy, carol.id, c.conversation,
       FALSE, FALSE, '2026-01-09'::timestamptz, '<' || c.conversation || '@acme.example.com>'
FROM kappa_copy c
JOIN email_contacts carol ON carol.link_id = c.link_id AND carol.email_address = 'carol@acme.example.com'
UNION ALL
SELECT md5('kappa-copy-dave' || c.copy)::uuid, c.id, c.link_id, 'kappa-d:' || c.copy, carol.id, c.conversation,
       FALSE, c.dave = 'draft', c.ts,
       CASE WHEN c.dave = 'reply' THEN '<' || c.copy || '-reply@acme.example.com>' END
FROM kappa_copy c
JOIN email_contacts carol ON carol.link_id = c.link_id AND carol.email_address = 'carol@acme.example.com'
WHERE c.dave IS NOT NULL;

-- Carol writes to Olga and Ari; the later message goes to Olga, Dave copied.
INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
SELECT md5('kappa-copy-first' || c.copy)::uuid, member.id, 'TO'::email_recipient_type
FROM kappa_copy c
JOIN email_contacts member ON member.link_id = c.link_id
 AND member.email_address IN ('olga@kappa.example.com', 'ari@kappa.example.com')
UNION ALL
SELECT md5('kappa-copy-dave' || c.copy)::uuid, olga.id, 'TO'
FROM kappa_copy c
JOIN email_contacts olga ON olga.link_id = c.link_id AND olga.email_address = 'olga@kappa.example.com'
WHERE c.dave IS NOT NULL
UNION ALL
SELECT md5('kappa-copy-dave' || c.copy)::uuid, dave.id, 'CC'
FROM kappa_copy c
JOIN email_contacts dave ON dave.link_id = c.link_id AND dave.email_address = 'dave@acme.example.com'
WHERE c.dave IS NOT NULL;
