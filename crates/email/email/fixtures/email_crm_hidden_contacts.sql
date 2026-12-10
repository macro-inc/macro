-- Fixture for the CRM Team read's hidden-contact rule: what a plain member,
-- an admin and the owner of one team list for a company and a contact.
--
--   • Team Kappa: Olga (owner) holds the mail in Gmail, Ari (admin) holds none,
--     Mia (member) holds one thread, and Otto (member) holds copies of some of
--     Olga's cases in Outlook. Every primary inbox consents in all mode.
--   • Acme (acme.example.com) is the record read. Carol is its contact on
--     every thread; Dave is an Acme contact the team has hidden. Erin is a
--     visible contact of Hidco, a hidden company. Frank's address is outside
--     the domains of his company, Offco, whose email sync is off. Kim is a
--     hidden contact at the team's own domain.
--   • Olga's threads, one conversation each, newest first:
--       plain        Carol to Olga
--       hidden       Carol to Olga, Dave copied
--       company      Carol to Olga, Erin copied
--       draft        Carol to Olga, and Olga's unsent reply copying Dave
--       sync_off     Carol to Olga, Frank copied
--       own_domain   Carol to Olga, Kim copied
--       foreign_row  Carol to Olga, Dave copied through the contact row of
--                    Mia's inbox rather than Olga's
--     Mia's thread:
--       mine         Carol to Mia, Dave copied
--     Otto's Outlook threads, each like Olga's case of the same name:
--       outlook_plain, outlook_hidden, outlook_company, outlook_draft,
--       outlook_sync_off
--   • Olga's threads that only Kappa's own domain writes:
--       internal        Olga to Kim
--       internal_draft  Olga to Kim, and Olga's unsent reply to Carol

INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
('00000000-0000-4000-8000-000000000201', 'olga@kappa.example.com', 'olga@kappa.example.com', 'kappa-olga'),
('00000000-0000-4000-8000-000000000202', 'ari@kappa.example.com', 'ari@kappa.example.com', 'kappa-ari'),
('00000000-0000-4000-8000-000000000203', 'mia@kappa.example.com', 'mia@kappa.example.com', 'kappa-mia'),
('00000000-0000-4000-8000-000000000204', 'otto@kappa.example.com', 'otto@kappa.example.com', 'kappa-otto');
INSERT INTO "User" (id, email, macro_user_id) VALUES
('macro|olga@kappa.example.com', 'olga@kappa.example.com', '00000000-0000-4000-8000-000000000201'),
('macro|ari@kappa.example.com', 'ari@kappa.example.com', '00000000-0000-4000-8000-000000000202'),
('macro|mia@kappa.example.com', 'mia@kappa.example.com', '00000000-0000-4000-8000-000000000203'),
('macro|otto@kappa.example.com', 'otto@kappa.example.com', '00000000-0000-4000-8000-000000000204');
INSERT INTO team (id, name, owner_id, seat_count) VALUES
('00000000-0000-4000-8000-000000000200', 'Team Kappa', 'macro|olga@kappa.example.com', 4);
INSERT INTO team_user (team_id, user_id, team_role) VALUES
('00000000-0000-4000-8000-000000000200', 'macro|olga@kappa.example.com', 'owner'),
('00000000-0000-4000-8000-000000000200', 'macro|ari@kappa.example.com', 'admin'),
('00000000-0000-4000-8000-000000000200', 'macro|mia@kappa.example.com', 'member'),
('00000000-0000-4000-8000-000000000200', 'macro|otto@kappa.example.com', 'member');
INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES
('00000000-0000-4000-8000-000000000200', TRUE);
INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active) VALUES
('00000000-0000-4000-8000-000000000211', 'macro|olga@kappa.example.com', 'kappa-olga', 'olga@kappa.example.com', 'GMAIL', TRUE),
('00000000-0000-4000-8000-000000000212', 'macro|ari@kappa.example.com', 'kappa-ari', 'ari@kappa.example.com', 'GMAIL', TRUE),
('00000000-0000-4000-8000-000000000213', 'macro|mia@kappa.example.com', 'kappa-mia', 'mia@kappa.example.com', 'GMAIL', TRUE),
('00000000-0000-4000-8000-000000000214', 'macro|otto@kappa.example.com', 'kappa-otto', 'otto@kappa.example.com', 'OUTLOOK', TRUE);
INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled)
SELECT '00000000-0000-4000-8000-000000000200', macro_id, id, TRUE FROM email_links
WHERE id IN ('00000000-0000-4000-8000-000000000211', '00000000-0000-4000-8000-000000000212',
             '00000000-0000-4000-8000-000000000213', '00000000-0000-4000-8000-000000000214');

INSERT INTO crm_companies (id, team_id, email_sync, hidden, first_interaction, last_interaction) VALUES
('00000000-0000-4000-8000-000000000241', '00000000-0000-4000-8000-000000000200', TRUE, FALSE, '2026-01-01', '2026-01-07'),
('00000000-0000-4000-8000-000000000242', '00000000-0000-4000-8000-000000000200', TRUE, TRUE, '2026-01-01', '2026-01-07'),
('00000000-0000-4000-8000-000000000243', '00000000-0000-4000-8000-000000000200', FALSE, FALSE, '2026-01-01', '2026-01-07');
INSERT INTO crm_domains (company_id, domain, team_id) VALUES
('00000000-0000-4000-8000-000000000241', 'acme.example.com', '00000000-0000-4000-8000-000000000200'),
('00000000-0000-4000-8000-000000000242', 'hidco.example.com', '00000000-0000-4000-8000-000000000200'),
('00000000-0000-4000-8000-000000000243', 'offco.example.com', '00000000-0000-4000-8000-000000000200');
-- Each contact's address reaches crm_contact_emails through its trigger.
INSERT INTO crm_contacts (id, company_id, team_id, email, hidden, first_interaction, last_interaction) VALUES
('00000000-0000-4000-8000-000000000251', '00000000-0000-4000-8000-000000000241', '00000000-0000-4000-8000-000000000200', 'carol@acme.example.com', FALSE, '2026-01-01', '2026-01-07'),
('00000000-0000-4000-8000-000000000252', '00000000-0000-4000-8000-000000000241', '00000000-0000-4000-8000-000000000200', 'dave@acme.example.com', TRUE, '2026-01-01', '2026-01-07'),
('00000000-0000-4000-8000-000000000253', '00000000-0000-4000-8000-000000000242', '00000000-0000-4000-8000-000000000200', 'erin@hidco.example.com', FALSE, '2026-01-01', '2026-01-07'),
('00000000-0000-4000-8000-000000000254', '00000000-0000-4000-8000-000000000243', '00000000-0000-4000-8000-000000000200', 'frank@offsite.example.com', FALSE, '2026-01-01', '2026-01-07'),
('00000000-0000-4000-8000-000000000255', NULL, '00000000-0000-4000-8000-000000000200', 'kim@kappa.example.com', TRUE, '2026-01-01', '2026-01-07');

-- Every address each inbox knows, as `<link>:<address>` ids.
CREATE TEMP TABLE kappa_contact AS
SELECT l.id AS link_id, a.email, md5(l.id::text || a.email)::uuid AS id
FROM email_links l
CROSS JOIN (VALUES ('olga@kappa.example.com'), ('mia@kappa.example.com'), ('carol@acme.example.com'),
                   ('dave@acme.example.com'), ('erin@hidco.example.com'), ('frank@offsite.example.com'),
                   ('kim@kappa.example.com'), ('otto@kappa.example.com')) AS a(email)
WHERE l.id IN ('00000000-0000-4000-8000-000000000211', '00000000-0000-4000-8000-000000000213',
               '00000000-0000-4000-8000-000000000214');
INSERT INTO email_contacts (id, link_id, email_address)
SELECT id, link_id, email FROM kappa_contact;

-- name, inbox, day, the copied address (if any) and whether only a draft copies it.
CREATE TEMP TABLE kappa_thread AS
SELECT md5('kappa-thread' || name)::uuid AS id, name, link_id, owner_email,
       ('2026-01-01'::timestamptz + make_interval(days => day)) AS ts, copied, draft_only
FROM (VALUES
    ('plain', '00000000-0000-4000-8000-000000000211'::uuid, 'olga@kappa.example.com', 7, NULL, FALSE),
    ('hidden', '00000000-0000-4000-8000-000000000211'::uuid, 'olga@kappa.example.com', 6, 'dave@acme.example.com', FALSE),
    ('company', '00000000-0000-4000-8000-000000000211'::uuid, 'olga@kappa.example.com', 5, 'erin@hidco.example.com', FALSE),
    ('draft', '00000000-0000-4000-8000-000000000211'::uuid, 'olga@kappa.example.com', 4, 'dave@acme.example.com', TRUE),
    ('sync_off', '00000000-0000-4000-8000-000000000211'::uuid, 'olga@kappa.example.com', 3, 'frank@offsite.example.com', FALSE),
    ('own_domain', '00000000-0000-4000-8000-000000000211'::uuid, 'olga@kappa.example.com', 2, 'kim@kappa.example.com', FALSE),
    ('foreign_row', '00000000-0000-4000-8000-000000000211'::uuid, 'olga@kappa.example.com', 0, NULL, FALSE),
    ('mine', '00000000-0000-4000-8000-000000000213'::uuid, 'mia@kappa.example.com', 1, 'dave@acme.example.com', FALSE),
    ('outlook_plain', '00000000-0000-4000-8000-000000000214'::uuid, 'otto@kappa.example.com', 7, NULL, FALSE),
    ('outlook_hidden', '00000000-0000-4000-8000-000000000214'::uuid, 'otto@kappa.example.com', 6, 'dave@acme.example.com', FALSE),
    ('outlook_company', '00000000-0000-4000-8000-000000000214'::uuid, 'otto@kappa.example.com', 5, 'erin@hidco.example.com', FALSE),
    ('outlook_draft', '00000000-0000-4000-8000-000000000214'::uuid, 'otto@kappa.example.com', 4, 'dave@acme.example.com', TRUE),
    ('outlook_sync_off', '00000000-0000-4000-8000-000000000214'::uuid, 'otto@kappa.example.com', 3, 'frank@offsite.example.com', FALSE)
) AS thread(name, link_id, owner_email, day, copied, draft_only);

INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
SELECT id, 'kappa:' || name, link_id, TRUE, ts, ts FROM kappa_thread;

-- Carol writes each thread; the draft thread's unsent reply comes after.
INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft,
                            internal_date_ts, global_id)
SELECT md5('kappa-message' || t.name)::uuid, t.id, t.link_id, 'kappa-m:' || t.name, carol.id, t.name, FALSE, FALSE,
       t.ts, '<' || t.name || '@acme.example.com>'
FROM kappa_thread t
JOIN kappa_contact carol ON carol.link_id = t.link_id AND carol.email = 'carol@acme.example.com'
UNION ALL
SELECT md5('kappa-draft' || t.name)::uuid, t.id, t.link_id, 'kappa-d:' || t.name, owner.id, t.name, FALSE, TRUE,
       t.ts + interval '1 hour', NULL
FROM kappa_thread t
JOIN kappa_contact owner ON owner.link_id = t.link_id AND owner.email = t.owner_email
WHERE t.draft_only;

INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
SELECT md5('kappa-message' || t.name)::uuid, owner.id, 'TO'::email_recipient_type
FROM kappa_thread t
JOIN kappa_contact owner ON owner.link_id = t.link_id AND owner.email = t.owner_email
UNION ALL
SELECT md5('kappa-message' || t.name)::uuid, copied.id, 'CC'
FROM kappa_thread t
JOIN kappa_contact copied ON copied.link_id = t.link_id AND copied.email = t.copied
WHERE NOT t.draft_only
UNION ALL
SELECT md5('kappa-draft' || t.name)::uuid, carol.id, 'TO'
FROM kappa_thread t
JOIN kappa_contact carol ON carol.link_id = t.link_id AND carol.email = 'carol@acme.example.com'
WHERE t.draft_only
UNION ALL
SELECT md5('kappa-draft' || t.name)::uuid, copied.id, 'CC'
FROM kappa_thread t
JOIN kappa_contact copied ON copied.link_id = t.link_id AND copied.email = t.copied
WHERE t.draft_only;

-- foreign_row's Cc names Dave through Mia's inbox's contact row.
INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
SELECT md5('kappa-message' || 'foreign_row')::uuid, dave.id, 'CC'
FROM kappa_contact dave
WHERE dave.link_id = '00000000-0000-4000-8000-000000000213' AND dave.email = 'dave@acme.example.com';

-- Outlook keeps folder membership on the message, not in label rows.
UPDATE email_messages
SET mailbox_state = '{"in_inbox":true,"in_trash":false,"in_junk":false,"attention":"primary"}'
WHERE link_id = '00000000-0000-4000-8000-000000000214';

INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
SELECT md5('kappa-thread' || name)::uuid, 'kappa:' || name, '00000000-0000-4000-8000-000000000211', TRUE,
       '2026-01-09'::timestamptz, '2026-01-09'::timestamptz
FROM (VALUES ('internal'), ('internal_draft')) AS thread(name);

INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft,
                            internal_date_ts, global_id)
SELECT md5('kappa-message' || name)::uuid, md5('kappa-thread' || name)::uuid, olga.link_id,
       'kappa-m:' || name, olga.id, name, TRUE, FALSE, '2026-01-09'::timestamptz,
       '<' || name || '@kappa.example.com>'
FROM (VALUES ('internal'), ('internal_draft')) AS thread(name)
JOIN kappa_contact olga ON olga.link_id = '00000000-0000-4000-8000-000000000211'
                       AND olga.email = 'olga@kappa.example.com'
UNION ALL
SELECT md5('kappa-draft' || 'internal_draft')::uuid, md5('kappa-thread' || 'internal_draft')::uuid, olga.link_id,
       'kappa-d:internal_draft', olga.id, 'internal_draft', FALSE, TRUE, '2026-01-09 01:00'::timestamptz, NULL
FROM kappa_contact olga
WHERE olga.link_id = '00000000-0000-4000-8000-000000000211' AND olga.email = 'olga@kappa.example.com';

INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
SELECT md5('kappa-message' || name)::uuid, kim.id, 'TO'::email_recipient_type
FROM (VALUES ('internal'), ('internal_draft')) AS thread(name)
JOIN kappa_contact kim ON kim.link_id = '00000000-0000-4000-8000-000000000211'
                      AND kim.email = 'kim@kappa.example.com'
UNION ALL
SELECT md5('kappa-draft' || 'internal_draft')::uuid, carol.id, 'TO'
FROM kappa_contact carol
WHERE carol.link_id = '00000000-0000-4000-8000-000000000211' AND carol.email = 'carol@acme.example.com';
