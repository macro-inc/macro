-- On top of team.sql: a member, a stranger, and a teammate removed since.
INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('c3333333-3333-3333-3333-333333333333', 'member', 'member@example.com', 'cus_tb_member'),
    ('c4444444-4444-4444-4444-444444444444', 'stranger', 'stranger@example.com', 'cus_tb_stranger'),
    ('c6666666-6666-6666-6666-666666666666', 'gone', 'gone@example.com', 'cus_tb_gone');

INSERT INTO "User" (id, email, macro_user_id, "isAgent")
VALUES
    ('macro|member@example.com', 'member@example.com', 'c3333333-3333-3333-3333-333333333333', false),
    ('macro|stranger@example.com', 'stranger@example.com', 'c4444444-4444-4444-4444-444444444444', false),
    ('macro|gone@example.com', 'gone@example.com', 'c6666666-6666-6666-6666-666666666666', true);
