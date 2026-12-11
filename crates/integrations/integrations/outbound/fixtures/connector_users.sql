INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
('019a0000-0000-7000-8000-000000000012', 'connector-other', 'other@example.com', 'connector-other');
INSERT INTO "User" (id, email, macro_user_id) VALUES
('macro|other@example.com', 'other@example.com', '019a0000-0000-7000-8000-000000000012');
