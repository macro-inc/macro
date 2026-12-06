INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('c1111111-1111-1111-1111-111111111111', 'agent', 'agent@example.com', 'cus_tb_agent'),
    ('c2222222-2222-2222-2222-222222222222', 'owner', 'owner@example.com', 'cus_tb_owner'),
    ('c5555555-5555-5555-5555-555555555555', 'other', 'other@example.com', 'cus_tb_other');

INSERT INTO "User" (id, email, macro_user_id, "isAgent")
VALUES
    ('macro|agent@example.com', 'agent@example.com', 'c1111111-1111-1111-1111-111111111111', true),
    ('macro|owner@example.com', 'owner@example.com', 'c2222222-2222-2222-2222-222222222222', false),
    ('macro|other@example.com', 'other@example.com', 'c5555555-5555-5555-5555-555555555555', true);

INSERT INTO team (id, name, owner_id)
VALUES ('00000000-0000-0000-0000-0000000007ea', 'Team', 'macro|owner@example.com');
