INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('c1111111-1111-1111-1111-111111111111', 'agent', 'agent@example.com', 'cus_tb_agent'),
    ('c2222222-2222-2222-2222-222222222222', 'owner', 'owner@example.com', 'cus_tb_owner'),
    ('c3333333-3333-3333-3333-333333333333', 'member', 'member@example.com', 'cus_tb_member'),
    ('c4444444-4444-4444-4444-444444444444', 'stranger', 'stranger@example.com', 'cus_tb_stranger');

INSERT INTO "User" (id, email, macro_user_id, "isAgent")
VALUES
    ('macro|agent@example.com', 'agent@example.com', 'c1111111-1111-1111-1111-111111111111', true),
    ('macro|owner@example.com', 'owner@example.com', 'c2222222-2222-2222-2222-222222222222', false),
    ('macro|member@example.com', 'member@example.com', 'c3333333-3333-3333-3333-333333333333', false),
    ('macro|stranger@example.com', 'stranger@example.com', 'c4444444-4444-4444-4444-444444444444', false);

INSERT INTO team (id, name, owner_id)
VALUES ('00000000-0000-0000-0000-0000000007ea', 'Team', 'macro|owner@example.com');

INSERT INTO team_user (user_id, team_id, team_role)
VALUES
    ('macro|owner@example.com', '00000000-0000-0000-0000-0000000007ea', 'owner'),
    ('macro|member@example.com', '00000000-0000-0000-0000-0000000007ea', 'member'),
    ('macro|agent@example.com', '00000000-0000-0000-0000-0000000007ea', 'member');

INSERT INTO team_agents (user_id, team_id, created_by, persona_seed)
VALUES ('macro|agent@example.com', '00000000-0000-0000-0000-0000000007ea', 'macro|owner@example.com', '{}');

INSERT INTO "Document" (id, name, "fileType", owner)
VALUES ('00000000-0000-0000-0000-0000000000d1', 'Ongoing work', 'md', 'macro|agent@example.com');

INSERT INTO document_sub_type (document_id, sub_type)
VALUES ('00000000-0000-0000-0000-0000000000d1', 'task');

-- 90 runtime minutes on Nov 20 and 30 on Nov 21; a typed entry never counts.
INSERT INTO time_entry (id, task_id, user_id, entry_date, minutes, source, wake_id)
VALUES
    ('00000000-0000-0000-0000-0000000000e1', '00000000-0000-0000-0000-0000000000d1', 'macro|agent@example.com', '2026-11-20', 90, 'runtime', '00000000-0000-0000-0000-0000000000f1'),
    ('00000000-0000-0000-0000-0000000000e2', '00000000-0000-0000-0000-0000000000d1', 'macro|agent@example.com', '2026-11-21', 30, 'runtime', '00000000-0000-0000-0000-0000000000f2'),
    ('00000000-0000-0000-0000-0000000000e3', '00000000-0000-0000-0000-0000000000d1', 'macro|agent@example.com', '2026-11-21', 500, 'manual', NULL);
