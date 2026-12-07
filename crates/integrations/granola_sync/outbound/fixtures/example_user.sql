INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
('019a0000-0000-7000-8000-0000000000e1', 'granola-example', 'granola@example.com', 'granola-example');
INSERT INTO "User" (id, email, macro_user_id) VALUES
('macro|granola@example.com', 'granola@example.com', '019a0000-0000-7000-8000-0000000000e1');
