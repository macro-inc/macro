-- A team with its admin (who invited both agents), a person on it, and two
-- agent teammates, Ada and Bo; and the model calls billed to the admin for
-- each agent, plus the person's own.
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('0193a1b2-0000-7000-8000-000000000011', 'admin@example.com', 'admin@example.com', 'cus_admin'),
    ('0193a1b2-0000-7000-8000-000000000012', 'person@example.com', 'person@example.com', 'cus_person'),
    ('0193a1b2-0000-7000-8000-000000000013', 'ada@agents.macro.invalid', 'ada@agents.macro.invalid', 'cus_ada'),
    ('0193a1b2-0000-7000-8000-000000000014', 'bo@agents.macro.invalid', 'bo@agents.macro.invalid', 'cus_bo');

INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES
    ('macro|admin@example.com', 'admin@example.com', '0193a1b2-0000-7000-8000-000000000011', FALSE),
    ('macro|person@example.com', 'person@example.com', '0193a1b2-0000-7000-8000-000000000012', FALSE),
    ('macro|ada@agents.macro.invalid', 'ada@agents.macro.invalid', '0193a1b2-0000-7000-8000-000000000013', TRUE),
    ('macro|bo@agents.macro.invalid', 'bo@agents.macro.invalid', '0193a1b2-0000-7000-8000-000000000014', TRUE);

INSERT INTO team (id, name, owner_id) VALUES
    ('0193a1b2-0000-7000-8000-0000000000aa', 'Agents', 'macro|admin@example.com'),
    ('0193a1b2-0000-7000-8000-0000000000bb', 'Elsewhere', 'macro|person@example.com');

INSERT INTO team_agents (user_id, team_id, created_by, persona_seed) VALUES
    ('macro|ada@agents.macro.invalid', '0193a1b2-0000-7000-8000-0000000000aa', 'macro|admin@example.com',
     '{"creator_id": "macro|admin@example.com", "name": "Ada", "job_description": "", "personality": ""}'),
    ('macro|bo@agents.macro.invalid', '0193a1b2-0000-7000-8000-0000000000aa', 'macro|admin@example.com',
     '{"creator_id": "macro|admin@example.com", "name": "Bo", "job_description": "", "personality": ""}');

INSERT INTO ai_usage (id, feature, user_id, agent_user_id, model, input_tokens, output_tokens, total, count_usage, created_at) VALUES
    -- Ada: $1 today (counted), $2.50 three days ago, $4 ten days ago
    -- (counted), and $9.99 forty days ago, outside the read.
    ('0193a1b2-0000-7000-8000-000000000101', 'agent_session', 'macro|admin@example.com', 'macro|ada@agents.macro.invalid', 'test-model', 1, 1, 1.0, TRUE, now()),
    ('0193a1b2-0000-7000-8000-000000000102', 'agent_session', 'macro|admin@example.com', 'macro|ada@agents.macro.invalid', 'test-model', 1, 1, 2.5, FALSE, now() - interval '3 days'),
    ('0193a1b2-0000-7000-8000-000000000103', 'agent_session', 'macro|admin@example.com', 'macro|ada@agents.macro.invalid', 'test-model', 1, 1, 4.0, TRUE, now() - interval '10 days'),
    ('0193a1b2-0000-7000-8000-000000000104', 'agent_session', 'macro|admin@example.com', 'macro|ada@agents.macro.invalid', 'test-model', 1, 1, 9.99, TRUE, now() - interval '40 days'),
    -- Bo: $7 today.
    ('0193a1b2-0000-7000-8000-000000000105', 'agent_session', 'macro|admin@example.com', 'macro|bo@agents.macro.invalid', 'test-model', 1, 1, 7.0, TRUE, now()),
    -- The person's own call.
    ('0193a1b2-0000-7000-8000-000000000106', 'chat', 'macro|person@example.com', NULL, 'test-model', 1, 1, 5.0, TRUE, now());
