INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('c1111111-1111-1111-1111-111111111111', 'timmy', 'timmy@example.com', 'cus_ir_timmy'),
    ('c2222222-2222-2222-2222-222222222222', 'tess', 'tess@example.com', 'cus_ir_tess'),
    ('c3333333-3333-3333-3333-333333333333', 'owner', 'owner@example.com', 'cus_ir_owner');

INSERT INTO "User" (id, email, macro_user_id, "isAgent")
VALUES
    ('macro|timmy@example.com', 'timmy@example.com', 'c1111111-1111-1111-1111-111111111111', true),
    ('macro|tess@example.com', 'tess@example.com', 'c2222222-2222-2222-2222-222222222222', true),
    ('macro|owner@example.com', 'owner@example.com', 'c3333333-3333-3333-3333-333333333333', false);

INSERT INTO team (id, name, owner_id)
VALUES ('00000000-0000-0000-0000-00000000007e', 'Team', 'macro|owner@example.com');
