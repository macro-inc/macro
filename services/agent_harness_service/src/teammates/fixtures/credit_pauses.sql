INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('c1111111-1111-1111-1111-111111111111', 'agent', 'agent@example.com', 'cus_cp_agent'),
    ('c2222222-2222-2222-2222-222222222222', 'creator', 'creator@example.com', 'cus_cp_creator');

INSERT INTO "User" (id, email, macro_user_id, "isAgent")
VALUES
    ('macro|agent@example.com', 'agent@example.com', 'c1111111-1111-1111-1111-111111111111', true),
    ('macro|creator@example.com', 'creator@example.com', 'c2222222-2222-2222-2222-222222222222', false);
