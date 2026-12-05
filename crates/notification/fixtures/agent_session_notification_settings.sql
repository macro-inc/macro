INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('60000000-0000-0000-0000-000000000001', 'alice@example.com', 'alice@example.com', 'cus_alice'),
    ('60000000-0000-0000-0000-000000000002', 'bob@example.com', 'bob@example.com', 'cus_bob');
INSERT INTO "User" (id, email, macro_user_id) VALUES
    ('macro|alice@example.com', 'alice@example.com', '60000000-0000-0000-0000-000000000001'),
    ('macro|bob@example.com', 'bob@example.com', '60000000-0000-0000-0000-000000000002');
INSERT INTO agent_session (id, owner_id, bot_id, model, harness, workspace) VALUES
    ('62000000-0000-0000-0000-000000000001', 'macro|alice@example.com', '00000000-0000-0000-0000-00000000a9e7', 'model', 'harness', '/workspace'),
    ('62000000-0000-0000-0000-000000000002', 'macro|alice@example.com', '00000000-0000-0000-0000-00000000a9e7', 'model', 'harness', '/workspace');
