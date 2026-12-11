-- Olu owns the team and Kim is a member. Acme is the team's, with a team
-- person and one private to Kim; Kim's company is private to her.
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('0d000000-0000-0000-0000-000000000001', 'olu@deletion.example', 'olu@deletion.example', 'deletion_olu'),
    ('0d000000-0000-0000-0000-000000000002', 'kim@deletion.example', 'kim@deletion.example', 'deletion_kim');
INSERT INTO "User" (id, email, macro_user_id) VALUES
    ('macro|olu@deletion.example', 'olu@deletion.example', '0d000000-0000-0000-0000-000000000001'),
    ('macro|kim@deletion.example', 'kim@deletion.example', '0d000000-0000-0000-0000-000000000002');
INSERT INTO team (id, name, owner_id) VALUES
    ('7d000000-0000-0000-0000-000000000001', 'Deletion team', 'macro|olu@deletion.example');
INSERT INTO team_user (team_id, user_id, team_role) VALUES
    ('7d000000-0000-0000-0000-000000000001', 'macro|olu@deletion.example', 'owner'),
    ('7d000000-0000-0000-0000-000000000001', 'macro|kim@deletion.example', 'member');
INSERT INTO crm_companies (id, team_id, hidden, email_sync, manually_created, first_interaction, last_interaction) VALUES
    ('c1000000-0000-0000-0000-000000000001', '7d000000-0000-0000-0000-000000000001', FALSE, TRUE, FALSE, '2026-01-01', '2026-02-01'),
    ('c1000000-0000-0000-0000-000000000002', '7d000000-0000-0000-0000-000000000001', FALSE, TRUE, FALSE, '2026-01-01', '2026-02-01');
INSERT INTO crm_domains (company_id, team_id, domain, created_at) VALUES
    ('c1000000-0000-0000-0000-000000000001', '7d000000-0000-0000-0000-000000000001', 'acme.example', '2026-01-01'),
    ('c1000000-0000-0000-0000-000000000002', '7d000000-0000-0000-0000-000000000001', 'kims.example', '2026-01-01');
INSERT INTO crm_contacts (id, company_id, email, team_id, hidden, first_interaction, last_interaction) VALUES
    ('a1000000-0000-0000-0000-000000000001', 'c1000000-0000-0000-0000-000000000001', 'ada@acme.example', '7d000000-0000-0000-0000-000000000001', FALSE, '2026-01-01', '2026-02-01'),
    ('a1000000-0000-0000-0000-000000000002', 'c1000000-0000-0000-0000-000000000001', 'kims.friend@acme.example', '7d000000-0000-0000-0000-000000000001', FALSE, '2026-01-01', '2026-02-01');
UPDATE crm_companies SET visibility = 'private', user_id = 'macro|kim@deletion.example'
    WHERE id = 'c1000000-0000-0000-0000-000000000002';
UPDATE crm_contacts SET visibility = 'private', user_id = 'macro|kim@deletion.example'
    WHERE id = 'a1000000-0000-0000-0000-000000000002';
