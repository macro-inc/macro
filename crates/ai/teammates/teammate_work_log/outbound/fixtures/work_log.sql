INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('b1111111-1111-1111-1111-111111111111', 'agent', 'agent@example.com', 'cus_wl_agent'),
    ('b2222222-2222-2222-2222-222222222222', 'owner', 'owner@example.com', 'cus_wl_owner');

INSERT INTO "User" (id, email, macro_user_id, "isAgent")
VALUES
    ('macro|agent@example.com', 'agent@example.com', 'b1111111-1111-1111-1111-111111111111', true),
    ('macro|owner@example.com', 'owner@example.com', 'b2222222-2222-2222-2222-222222222222', false);

INSERT INTO team (id, name, owner_id)
VALUES ('00000000-0000-0000-0000-00000000007e', 'Team', 'macro|owner@example.com');
