-- Runs after `email_dynamic_query_crm_scope`: Team Alpha's CRM company on
-- acme.example.com, synced, so a CRM scope on that domain passes the
-- team's pre-check.
INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction)
VALUES ('c0000001-0000-0000-0000-000000000001', 'e0000001-0000-0000-0000-000000000001', TRUE, NOW(), NOW());
INSERT INTO crm_domains (company_id, domain, team_id)
VALUES ('c0000001-0000-0000-0000-000000000001', 'acme.example.com', 'e0000001-0000-0000-0000-000000000001');
