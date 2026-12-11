-- Fictional members: one who adds records, a teammate, and one with private records off.
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000b1','team-owner@example.com','team-owner@example.com','visibility_fixture_1');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|team-owner@example.com','team-owner@example.com','00000000-0000-0000-0000-0000000000b1');
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000b2','record-owner@example.com','record-owner@example.com','visibility_fixture_2');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|record-owner@example.com','record-owner@example.com','00000000-0000-0000-0000-0000000000b2');
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000b3','teammate@example.com','teammate@example.com','visibility_fixture_3');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|teammate@example.com','teammate@example.com','00000000-0000-0000-0000-0000000000b3');
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000b4','flag-off@example.com','flag-off@example.com','visibility_fixture_4');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|flag-off@example.com','flag-off@example.com','00000000-0000-0000-0000-0000000000b4');
INSERT INTO team(id,name,owner_id) VALUES ('00000000-0000-0000-0000-0000000000b0','[dev-verify] Visibility team','macro|team-owner@example.com');
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000b0','macro|team-owner@example.com','owner',true);
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000b0','macro|record-owner@example.com','member',true);
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000b0','macro|teammate@example.com','member',true);
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000b0','macro|flag-off@example.com','member',true);
-- A Team company the record owner added, with one Team person.
INSERT INTO crm_companies(id,team_id,custom_name,visibility,user_id,created_by,manually_created,first_interaction,last_interaction) VALUES ('00000000-0000-0000-0000-000000000bc1','00000000-0000-0000-0000-0000000000b0','[dev-verify] Added company','team',NULL,'macro|record-owner@example.com',true,'2026-01-01','2026-01-02');
INSERT INTO crm_domains(company_id,team_id,domain) VALUES ('00000000-0000-0000-0000-000000000bc1','00000000-0000-0000-0000-0000000000b0','added.example.com');
INSERT INTO crm_contacts(id,team_id,company_id,name,email,visibility,user_id,created_by,manually_created,first_interaction,last_interaction) VALUES ('00000000-0000-0000-0000-000000000b11','00000000-0000-0000-0000-0000000000b0','00000000-0000-0000-0000-000000000bc1','[dev-verify] Person at the added company','person-1@added.example.com','team',NULL,'macro|record-owner@example.com',true,'2026-01-01','2026-01-02');
-- The record owner's private company, and a Team person without a company they added.
INSERT INTO crm_companies(id,team_id,custom_name,visibility,user_id,created_by,manually_created,first_interaction,last_interaction) VALUES ('00000000-0000-0000-0000-000000000bc2','00000000-0000-0000-0000-0000000000b0','[dev-verify] Own private company','private','macro|record-owner@example.com','macro|record-owner@example.com',true,'2026-01-01','2026-01-02');
INSERT INTO crm_domains(company_id,team_id,domain) VALUES ('00000000-0000-0000-0000-000000000bc2','00000000-0000-0000-0000-0000000000b0','own.example.com');
INSERT INTO crm_contacts(id,team_id,company_id,name,email,visibility,user_id,created_by,manually_created,first_interaction,last_interaction) VALUES ('00000000-0000-0000-0000-000000000b12','00000000-0000-0000-0000-0000000000b0',NULL,'[dev-verify] Person to move','mover@mover.example.com','team',NULL,'macro|record-owner@example.com',true,'2026-01-01','2026-01-02');
-- The same for the member whose private records are off.
INSERT INTO crm_companies(id,team_id,custom_name,visibility,user_id,created_by,manually_created,first_interaction,last_interaction) VALUES ('00000000-0000-0000-0000-000000000bc3','00000000-0000-0000-0000-0000000000b0','[dev-verify] Flag-off private company','private','macro|flag-off@example.com','macro|flag-off@example.com',true,'2026-01-01','2026-01-02');
INSERT INTO crm_domains(company_id,team_id,domain) VALUES ('00000000-0000-0000-0000-000000000bc3','00000000-0000-0000-0000-0000000000b0','flag-off.example.com');
INSERT INTO crm_contacts(id,team_id,company_id,name,email,visibility,user_id,created_by,manually_created,first_interaction,last_interaction) VALUES ('00000000-0000-0000-0000-000000000b13','00000000-0000-0000-0000-0000000000b0',NULL,'[dev-verify] Person who stays','staying@stay.example.com','team',NULL,'macro|flag-off@example.com',true,'2026-01-01','2026-01-02');
