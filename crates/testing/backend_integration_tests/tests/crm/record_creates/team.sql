-- Fictional members of one team: who adds records, a teammate, an admin, and a member without CRM access.
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000c1','creator@example.com','creator@example.com','record_creates_fixture_1');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|creator@example.com','creator@example.com','00000000-0000-0000-0000-0000000000c1');
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000c2','teammate@example.com','teammate@example.com','record_creates_fixture_2');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|teammate@example.com','teammate@example.com','00000000-0000-0000-0000-0000000000c2');
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000c3','admin@example.com','admin@example.com','record_creates_fixture_3');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|admin@example.com','admin@example.com','00000000-0000-0000-0000-0000000000c3');
INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ('00000000-0000-0000-0000-0000000000c4','no-crm@example.com','no-crm@example.com','record_creates_fixture_4');
INSERT INTO "User"(id,email,macro_user_id) VALUES ('macro|no-crm@example.com','no-crm@example.com','00000000-0000-0000-0000-0000000000c4');
INSERT INTO team(id,name,owner_id) VALUES ('00000000-0000-0000-0000-0000000000c0','[dev-verify] Record creates team','macro|admin@example.com');
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000c0','macro|admin@example.com','owner',true);
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000c0','macro|creator@example.com','member',true);
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000c0','macro|teammate@example.com','member',true);
INSERT INTO team_user(team_id,user_id,team_role,crm_access) VALUES ('00000000-0000-0000-0000-0000000000c0','macro|no-crm@example.com','member',false);
