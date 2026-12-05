-- Drive's databases and forms, as one viewer sees them.
--
-- People: the viewer; a teammate on the viewer's team; a stranger.
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
('d1000000-0000-0000-0000-000000000001', 'viewer@drive.test', 'viewer@drive.test', 'stripe_drive_viewer'),
('d1000000-0000-0000-0000-000000000002', 'teammate@drive.test', 'teammate@drive.test', 'stripe_drive_teammate'),
('d1000000-0000-0000-0000-000000000003', 'stranger@drive.test', 'stranger@drive.test', 'stripe_drive_stranger');
INSERT INTO "User" (id, email, macro_user_id) VALUES
('macro|viewer@drive.test', 'viewer@drive.test', 'd1000000-0000-0000-0000-000000000001'),
('macro|teammate@drive.test', 'teammate@drive.test', 'd1000000-0000-0000-0000-000000000002'),
('macro|stranger@drive.test', 'stranger@drive.test', 'd1000000-0000-0000-0000-000000000003');
INSERT INTO team (id, name, owner_id) VALUES
('7ea00000-0000-0000-0000-000000000001', 'Drive team', 'macro|teammate@drive.test');
INSERT INTO team_user (user_id, team_id, team_role) VALUES
('macro|viewer@drive.test', '7ea00000-0000-0000-0000-000000000001', 'member'),
('macro|teammate@drive.test', '7ea00000-0000-0000-0000-000000000001', 'owner');

-- The viewer's folder.
INSERT INTO "Project" (id, name, "userId") VALUES
('f0100000-0000-0000-0000-000000000001', 'Planning', 'macro|viewer@drive.test');

-- Databases, oldest first:
--   1 owned:      the viewer's, filed in Planning.
--   2 shared:     the teammate's, shared with the viewer directly.
--   3 team:       the teammate's, shared with the team.
--   4 via form:   the stranger's, reached through a form the viewer edits.
--   5 poll:       the viewer's, behind a poll kept out of Drive.
--   6 trashed:    the viewer's, in the trash.
--   7 private:    the stranger's, not shared.
--   8 responses:  the stranger's, behind a form the viewer only responds to.
INSERT INTO databases (id) VALUES
('db100000-0000-0000-0000-000000000001'),
('db100000-0000-0000-0000-000000000002'),
('db100000-0000-0000-0000-000000000003'),
('db100000-0000-0000-0000-000000000004'),
('db100000-0000-0000-0000-000000000005'),
('db100000-0000-0000-0000-000000000006'),
('db100000-0000-0000-0000-000000000007'),
('db100000-0000-0000-0000-000000000008');
INSERT INTO database_entities (database_id, name, user_id, project_id, created_at, updated_at, trashed_at, appearance) VALUES
('db100000-0000-0000-0000-000000000001', 'Roadmap', 'macro|viewer@drive.test', 'f0100000-0000-0000-0000-000000000001', '2026-02-01T00:00:00Z', '2026-02-11T00:00:00Z', NULL, '{"icon":{"kind":"emoji","value":"🚀"},"color":"blue"}'),
('db100000-0000-0000-0000-000000000002', 'Budget', 'macro|teammate@drive.test', NULL, '2026-01-15T00:00:00Z', '2026-02-12T00:00:00Z', NULL, NULL),
('db100000-0000-0000-0000-000000000003', 'Hiring', 'macro|teammate@drive.test', NULL, '2026-02-03T00:00:00Z', '2026-02-13T00:00:00Z', NULL, NULL),
('db100000-0000-0000-0000-000000000004', 'Intake', 'macro|stranger@drive.test', NULL, '2026-02-04T00:00:00Z', '2026-02-14T00:00:00Z', NULL, NULL),
('db100000-0000-0000-0000-000000000005', 'Lunch poll', 'macro|viewer@drive.test', NULL, '2026-02-05T00:00:00Z', '2026-02-15T00:00:00Z', NULL, NULL),
('db100000-0000-0000-0000-000000000006', 'Old', 'macro|viewer@drive.test', NULL, '2026-02-06T00:00:00Z', '2026-02-16T00:00:00Z', '2026-02-20T00:00:00Z', NULL),
('db100000-0000-0000-0000-000000000007', 'Secret', 'macro|stranger@drive.test', NULL, '2026-02-07T00:00:00Z', '2026-02-17T00:00:00Z', NULL, NULL),
('db100000-0000-0000-0000-000000000008', 'Survey', 'macro|stranger@drive.test', NULL, '2026-02-08T00:00:00Z', '2026-02-18T00:00:00Z', NULL, NULL);
INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES
('db100000-0000-0000-0000-000000000001', 'database', 'macro|viewer@drive.test', 'user', 'owner'),
('db100000-0000-0000-0000-000000000002', 'database', 'macro|teammate@drive.test', 'user', 'owner'),
('db100000-0000-0000-0000-000000000002', 'database', 'macro|viewer@drive.test', 'user', 'view'),
('db100000-0000-0000-0000-000000000003', 'database', 'macro|teammate@drive.test', 'user', 'owner'),
('db100000-0000-0000-0000-000000000003', 'database', '7ea00000-0000-0000-0000-000000000001', 'team', 'view'),
('db100000-0000-0000-0000-000000000004', 'database', 'macro|stranger@drive.test', 'user', 'owner'),
('db100000-0000-0000-0000-000000000005', 'database', 'macro|viewer@drive.test', 'user', 'owner'),
('db100000-0000-0000-0000-000000000006', 'database', 'macro|viewer@drive.test', 'user', 'owner'),
('db100000-0000-0000-0000-000000000007', 'database', 'macro|stranger@drive.test', 'user', 'owner'),
('db100000-0000-0000-0000-000000000008', 'database', 'macro|stranger@drive.test', 'user', 'owner');

-- One table per form: a table holds at most one form.
INSERT INTO database_tables (id, database_id, name, position) VALUES
('7ab10000-0000-0000-0000-000000000001', 'db100000-0000-0000-0000-000000000001', 'Requests', 'a'),
('7ab10000-0000-0000-0000-000000000004', 'db100000-0000-0000-0000-000000000004', 'Submissions', 'a'),
('7ab10000-0000-0000-0000-000000000005', 'db100000-0000-0000-0000-000000000005', 'Votes', 'a'),
('7ab10000-0000-0000-0000-000000000006', 'db100000-0000-0000-0000-000000000001', 'Archive', 'b'),
('7ab10000-0000-0000-0000-000000000007', 'db100000-0000-0000-0000-000000000007', 'Answers', 'a'),
('7ab10000-0000-0000-0000-000000000008', 'db100000-0000-0000-0000-000000000008', 'Responses', 'a');

-- Forms, oldest first:
--   1 owned:      the viewer's, over Roadmap, filed in Planning.
--   4 edited:     the stranger's, over Intake, the viewer edits it.
--   5 poll:       the viewer's poll, kept out of Drive.
--   6 trashed:    the viewer's, in the trash.
--   7 public:     the stranger's public form; the viewer holds no grant.
--   8 respondent: the stranger's, the viewer may only respond.
INSERT INTO forms (id, name, description, owner_id, database_id, table_id, status, audience, is_hidden_in_drive, project_id, created_at, updated_at, trashed_at) VALUES
('f0000000-0000-0000-0000-000000000001', 'Feature requests', 'Ask for things', 'macro|viewer@drive.test', 'db100000-0000-0000-0000-000000000001', '7ab10000-0000-0000-0000-000000000001', 'open', 'members', false, 'f0100000-0000-0000-0000-000000000001', '2026-03-01T00:00:00Z', '2026-03-11T00:00:00Z', NULL),
('f0000000-0000-0000-0000-000000000004', 'Intake form', '', 'macro|stranger@drive.test', 'db100000-0000-0000-0000-000000000004', '7ab10000-0000-0000-0000-000000000004', 'closed', 'public', false, NULL, '2026-03-04T00:00:00Z', '2026-03-14T00:00:00Z', NULL),
('f0000000-0000-0000-0000-000000000005', 'Where to eat?', '', 'macro|viewer@drive.test', 'db100000-0000-0000-0000-000000000005', '7ab10000-0000-0000-0000-000000000005', 'open', 'members', true, NULL, '2026-03-05T00:00:00Z', '2026-03-15T00:00:00Z', NULL),
('f0000000-0000-0000-0000-000000000006', 'Old form', '', 'macro|viewer@drive.test', 'db100000-0000-0000-0000-000000000001', '7ab10000-0000-0000-0000-000000000006', 'open', 'members', false, NULL, '2026-03-06T00:00:00Z', '2026-03-16T00:00:00Z', '2026-03-20T00:00:00Z'),
('f0000000-0000-0000-0000-000000000007', 'Open call', '', 'macro|stranger@drive.test', 'db100000-0000-0000-0000-000000000007', '7ab10000-0000-0000-0000-000000000007', 'open', 'public', false, NULL, '2026-03-07T00:00:00Z', '2026-03-17T00:00:00Z', NULL),
('f0000000-0000-0000-0000-000000000008', 'Feedback', '', 'macro|stranger@drive.test', 'db100000-0000-0000-0000-000000000008', '7ab10000-0000-0000-0000-000000000008', 'open', 'members', false, NULL, '2026-03-08T00:00:00Z', '2026-03-18T00:00:00Z', NULL);
INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES
('f0000000-0000-0000-0000-000000000001', 'form', 'macro|viewer@drive.test', 'user', 'owner'),
('f0000000-0000-0000-0000-000000000004', 'form', 'macro|stranger@drive.test', 'user', 'owner'),
('f0000000-0000-0000-0000-000000000004', 'form', 'macro|viewer@drive.test', 'user', 'edit'),
('f0000000-0000-0000-0000-000000000005', 'form', 'macro|viewer@drive.test', 'user', 'owner'),
('f0000000-0000-0000-0000-000000000006', 'form', 'macro|viewer@drive.test', 'user', 'owner'),
('f0000000-0000-0000-0000-000000000007', 'form', 'macro|stranger@drive.test', 'user', 'owner'),
('f0000000-0000-0000-0000-000000000008', 'form', 'macro|stranger@drive.test', 'user', 'owner'),
('f0000000-0000-0000-0000-000000000008', 'form', 'macro|viewer@drive.test', 'user', 'view');
