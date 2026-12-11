-- Sam (a member) shared mailbox 01 with the team, then stopped. Kim's mailbox
-- 02 shares by rule. Each company below has people only mailbox 01 found,
-- and one kind of work done on it or them; the comment says what.
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('0e000000-0000-0000-0000-000000000001', 'admin@removal.example', 'admin@removal.example', 'removal_admin'),
    ('0e000000-0000-0000-0000-000000000002', 'sam@removal.example', 'sam@removal.example', 'removal_sam'),
    ('0e000000-0000-0000-0000-000000000003', 'kim@removal.example', 'kim@removal.example', 'removal_kim');
INSERT INTO "User" (id, email, macro_user_id) VALUES
    ('macro|admin@removal.example', 'admin@removal.example', '0e000000-0000-0000-0000-000000000001'),
    ('macro|sam@removal.example', 'sam@removal.example', '0e000000-0000-0000-0000-000000000002'),
    ('macro|kim@removal.example', 'kim@removal.example', '0e000000-0000-0000-0000-000000000003');
INSERT INTO team (id, name, owner_id) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'Removal team', 'macro|admin@removal.example');
INSERT INTO team_user (team_id, user_id, team_role) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'macro|admin@removal.example', 'owner'),
    ('7e000000-0000-0000-0000-000000000001', 'macro|sam@removal.example', 'member'),
    ('7e000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 'member');
INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES
    ('11000000-0000-0000-0000-000000000001', 'macro|sam@removal.example', 'fa_removal_sam', 'sam@removal.example', 'GMAIL'),
    ('11000000-0000-0000-0000-000000000002', 'macro|kim@removal.example', 'fa_removal_kim', 'kim@removal.example', 'GMAIL');
INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'macro|sam@removal.example', '11000000-0000-0000-0000-000000000001', FALSE);
INSERT INTO crm_email_rule_revisions (team_id, user_id, revision, link_id, schema_version, definition) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 1, '11000000-0000-0000-0000-000000000002', 1, '{}'),
    ('7e000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 2, '11000000-0000-0000-0000-000000000002', 1, '{}');
INSERT INTO crm_email_consent (team_id, user_id, link_id, mode, selected_enabled, active_rule_revision) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', '11000000-0000-0000-0000-000000000002', 'selected', TRUE, 2);

CREATE TEMP TABLE fixture_company (n text, domain text, hidden bool, manual bool, custom_name text);
INSERT INTO fixture_company VALUES
    ('01', 'alpha.example',   TRUE,  FALSE, NULL),       -- archived: archiving is not work
    ('02', 'beta.example',    FALSE, FALSE, NULL),       -- untouched
    ('03', 'gamma.example',   FALSE, FALSE, NULL),       -- Revenue set on the company
    ('04', 'delta.example',   FALSE, FALSE, NULL),       -- person 2 also found by Kim's mailbox
    ('05', 'epsilon.example', FALSE, FALSE, NULL),       -- a comment on person 1
    ('06', 'zeta.example',    FALSE, FALSE, NULL),       -- a task's Contacts names person 1
    ('07', 'eta.example',     FALSE, TRUE,  NULL),       -- made or edited by hand
    ('08', 'theta.example',   FALSE, FALSE, 'Theta Co'), -- renamed
    ('09', 'iota.example',    FALSE, FALSE, NULL),       -- in a CRM list
    ('0a', 'kappa.example',   FALSE, FALSE, NULL),       -- a favorite
    ('0b', 'lambda.example',  FALSE, FALSE, NULL),       -- a reminder
    ('0c', 'mu.example',      FALSE, FALSE, NULL),       -- another company merged into it
    ('0d', 'nu.example',      FALSE, FALSE, NULL),       -- Kim's active rule names it
    ('0e', 'xi.example',      FALSE, FALSE, NULL),       -- a task's Companies names it
    ('0f', 'omicron.example', FALSE, FALSE, NULL),       -- a pipeline cell names it
    ('10', 'pi.example',      FALSE, FALSE, NULL),       -- a comment on the company
    ('11', 'rho.example',     FALSE, FALSE, NULL);       -- another property references it
INSERT INTO crm_companies (id, team_id, hidden, email_sync, manually_created, custom_name, first_interaction, last_interaction)
SELECT ('c0000000-0000-0000-0000-0000000000' || n)::uuid, '7e000000-0000-0000-0000-000000000001',
       hidden, NOT hidden, manual, custom_name, '2026-01-01', '2026-02-01'
FROM fixture_company;
INSERT INTO crm_domains (company_id, team_id, domain, created_at)
SELECT ('c0000000-0000-0000-0000-0000000000' || n)::uuid, '7e000000-0000-0000-0000-000000000001', domain, '2026-01-01'
FROM fixture_company;
-- Two people per company, one at companies 06 to 11.
INSERT INTO crm_contacts (id, company_id, email, team_id, hidden, first_interaction, last_interaction)
SELECT ('a00000' || n || '-0000-0000-0000-00000000000' || m)::uuid, ('c0000000-0000-0000-0000-0000000000' || n)::uuid,
       'person' || m || '@' || domain, '7e000000-0000-0000-0000-000000000001', n = '01', '2026-01-01', '2026-02-01'
FROM fixture_company CROSS JOIN generate_series(1, 2) AS m
WHERE m = 1 OR n IN ('01', '02', '04', '05');
INSERT INTO crm_contact_sources (contact_id, link_id)
SELECT id, '11000000-0000-0000-0000-000000000001' FROM crm_contacts
WHERE team_id = '7e000000-0000-0000-0000-000000000001';
INSERT INTO crm_contact_sources (contact_id, link_id) VALUES
    ('a0000004-0000-0000-0000-000000000002', '11000000-0000-0000-0000-000000000002');
-- A second address for an untouched person.
INSERT INTO crm_contact_emails (contact_id, email, created_at) VALUES
    ('a0000002-0000-0000-0000-000000000001', 'p1@beta-mail.example', '2026-01-05');
-- What people add by hand to a person, which a restore must bring back.
UPDATE crm_contacts
SET role = 'Buyer', linkedin_url = 'https://www.linkedin.com/in/' || split_part(email, '@', 1) || '-example'
WHERE team_id = '7e000000-0000-0000-0000-000000000001';

-- People without a company, found by mailbox 01.
CREATE TEMP TABLE fixture_person (n int, manual bool);
INSERT INTO fixture_person VALUES
    (1, FALSE),  -- untouched
    (2, FALSE),  -- a favorite
    (3, FALSE),  -- a reminder
    (4, FALSE),  -- another person merged into them
    (5, FALSE),  -- Kim's active rule names them
    (6, FALSE),  -- a property set on them
    (7, FALSE),  -- a pipeline cell names them
    (8, FALSE),  -- another property references them
    (9, TRUE),   -- made or edited by hand
    (10, FALSE); -- only Kim's earlier, inactive rule names them
INSERT INTO crm_contacts (id, company_id, email, name, team_id, manually_created, first_interaction, last_interaction)
SELECT ('f0000000-0000-0000-0000-0000000000' || lpad(to_hex(n), 2, '0'))::uuid, NULL,
       'friend' || n || '@personal.example', 'Friend ' || n, '7e000000-0000-0000-0000-000000000001', manual,
       '2026-01-01', '2026-02-01'
FROM fixture_person;
INSERT INTO crm_contact_sources (contact_id, link_id)
SELECT ('f0000000-0000-0000-0000-0000000000' || lpad(to_hex(n), 2, '0'))::uuid, '11000000-0000-0000-0000-000000000001'
FROM fixture_person;

-- A company and person made by hand, which no mailbox found.
INSERT INTO crm_companies (id, team_id, manually_created, custom_name, first_interaction, last_interaction) VALUES
    ('c0000000-0000-0000-0000-0000000000aa', '7e000000-0000-0000-0000-000000000001', TRUE, 'Hand Made', '2026-01-01', '2026-02-01');
INSERT INTO crm_contacts (id, company_id, email, team_id, manually_created, first_interaction, last_interaction) VALUES
    ('a00000aa-0000-0000-0000-000000000001', 'c0000000-0000-0000-0000-0000000000aa', 'buyer@handmade.example',
     '7e000000-0000-0000-0000-000000000001', TRUE, '2026-01-01', '2026-02-01');

-- The work. Rows 03 and 05 of a pipeline name a company and a person.
INSERT INTO databases (id) VALUES ('db000000-0000-0000-0000-000000000001');
INSERT INTO database_tables (id, database_id, name, position) VALUES
    ('db100000-0000-0000-0000-000000000001', 'db000000-0000-0000-0000-000000000001', 'Pipeline', 'a');
INSERT INTO database_columns (id, table_id, property_definition_id, position) VALUES
    ('db200000-0000-0000-0000-000000000001', 'db100000-0000-0000-0000-000000000001', '00000001-0000-0000-0000-00000000000b', 'a');
INSERT INTO database_rows (id, table_id, position) VALUES
    ('e1000000-0000-0000-0000-000000000003', 'db100000-0000-0000-0000-000000000001', 'a'),
    ('e1000000-0000-0000-0000-000000000005', 'db100000-0000-0000-0000-000000000001', 'b');
INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES
    ('e0000000-0000-0000-0000-000000000001', 'c0000000-0000-0000-0000-000000000003', 'COMPANY',
     '00000001-0000-0000-0000-000000000012', '{"type":"Number","value":1000}'),
    ('e0000000-0000-0000-0000-000000000002', 'e1000000-0000-0000-0000-000000000001', 'TASK',
     '00000001-0000-0000-0000-000000000013',
     '{"type":"EntityReference","value":[{"entity_type":"CONTACT","entity_id":"a0000006-0000-0000-0000-000000000001"}]}'),
    ('e0000000-0000-0000-0000-000000000003', 'e1000000-0000-0000-0000-000000000002', 'TASK',
     '00000001-0000-0000-0000-00000000000c',
     '{"type":"EntityReference","value":[{"entity_type":"COMPANY","entity_id":"c0000000-0000-0000-0000-00000000000e"}]}'),
    ('e0000000-0000-0000-0000-000000000004', 'e1000000-0000-0000-0000-000000000003', 'DATABASE_ROW',
     '00000001-0000-0000-0000-00000000000b',
     '{"type":"EntityReference","value":[{"entity_type":"COMPANY","entity_id":"c0000000-0000-0000-0000-00000000000f"}]}'),
    ('e0000000-0000-0000-0000-000000000005', 'e1000000-0000-0000-0000-000000000004', 'TASK',
     '00000001-0000-0000-0000-00000000000b',
     '{"type":"EntityReference","value":[{"entity_type":"COMPANY","entity_id":"c0000000-0000-0000-0000-000000000011"}]}'),
    ('e0000000-0000-0000-0000-000000000006', 'f0000000-0000-0000-0000-000000000006', 'CONTACT',
     '00000001-0000-0000-0000-000000000012', '{"type":"Number","value":5}'),
    ('e0000000-0000-0000-0000-000000000007', 'e1000000-0000-0000-0000-000000000005', 'DATABASE_ROW',
     '00000001-0000-0000-0000-00000000000b',
     '{"type":"EntityReference","value":[{"entity_type":"CONTACT","entity_id":"f0000000-0000-0000-0000-000000000007"}]}'),
    ('e0000000-0000-0000-0000-000000000008', 'e1000000-0000-0000-0000-000000000006', 'TASK',
     '00000001-0000-0000-0000-00000000000b',
     '{"type":"EntityReference","value":[{"entity_type":"CONTACT","entity_id":"f0000000-0000-0000-0000-000000000008"}]}');
INSERT INTO comms_messages (id, sender_id, content, parent_entity_type, parent_entity_id) VALUES
    ('d0000000-0000-0000-0000-000000000001', 'macro|admin@removal.example', 'Spoke to them', 'crm_contact', 'a0000005-0000-0000-0000-000000000001'),
    ('d0000000-0000-0000-0000-000000000002', 'macro|admin@removal.example', 'Renewal in May', 'crm_company', 'c0000000-0000-0000-0000-000000000010');
INSERT INTO saved_view (id, user_id, name, config, updated_at) VALUES
    ('5a000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 'Prospects',
     '{"kind":"crm-list","teamId":"7e000000-0000-0000-0000-000000000001","companyIds":["c0000000-0000-0000-0000-000000000009"]}', now());
INSERT INTO favorite (user_id, entity_type, entity_id) VALUES
    ('macro|kim@removal.example', 'crm_company', 'c0000000-0000-0000-0000-00000000000a'),
    ('macro|kim@removal.example', 'crm_contact', 'f0000000-0000-0000-0000-000000000002');
INSERT INTO reminder (id, user_id, description, entity_type, entity_id, remind_at, next_run_at) VALUES
    ('b0000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 'Call back', 'crm_company',
     'c0000000-0000-0000-0000-00000000000b', '2026-03-01', '2026-03-01'),
    ('b0000000-0000-0000-0000-000000000002', 'macro|kim@removal.example', 'Call back', 'crm_contact',
     'f0000000-0000-0000-0000-000000000003', '2026-03-01', '2026-03-01');
INSERT INTO crm_email_rule_companies (team_id, user_id, revision, company_id) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 2, 'c0000000-0000-0000-0000-00000000000d');
INSERT INTO crm_email_rule_contacts (team_id, user_id, revision, contact_id) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 2, 'f0000000-0000-0000-0000-000000000005'),
    ('7e000000-0000-0000-0000-000000000001', 'macro|kim@removal.example', 1, 'f0000000-0000-0000-0000-00000000000a');
INSERT INTO crm_merges (id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result) VALUES
    ('9e000000-0000-0000-0000-000000000001', '7e000000-0000-0000-0000-000000000001', 'macro|admin@removal.example', 'company',
     '9e100000-0000-0000-0000-000000000001', 'fingerprint', 'c0000000-0000-0000-0000-00000000000c',
     ARRAY['9e200000-0000-0000-0000-000000000001']::uuid[], '{}'),
    ('9e000000-0000-0000-0000-000000000002', '7e000000-0000-0000-0000-000000000001', 'macro|admin@removal.example', 'contact',
     '9e100000-0000-0000-0000-000000000002', 'fingerprint', 'f0000000-0000-0000-0000-000000000004',
     ARRAY['9e200000-0000-0000-0000-000000000002']::uuid[], '{}');
INSERT INTO crm_company_aliases (retired_id, company_id, merge_id) VALUES
    ('9e200000-0000-0000-0000-000000000001', 'c0000000-0000-0000-0000-00000000000c', '9e000000-0000-0000-0000-000000000001');
INSERT INTO crm_contact_aliases (retired_id, contact_id, merge_id) VALUES
    ('9e200000-0000-0000-0000-000000000002', 'f0000000-0000-0000-0000-000000000004', '9e000000-0000-0000-0000-000000000002');
-- A domain the team blocked itself, which a removal never touches.
INSERT INTO crm_blocked_domains (team_id, domain) VALUES
    ('7e000000-0000-0000-0000-000000000001', 'blocked.example');
