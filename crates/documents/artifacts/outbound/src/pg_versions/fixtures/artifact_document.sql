INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES ('0190f5a0-0000-7000-8000-000000000002', 'artifact-owner', 'ava@example.com', 'test-artifact-owner');

INSERT INTO "User" (id, email, macro_user_id)
VALUES ('macro|ava@example.com', 'ava@example.com', '0190f5a0-0000-7000-8000-000000000002');

INSERT INTO "Document" (id, name, owner, "fileType")
VALUES ('0190f5a0-0000-7000-8000-000000000001', 'Pipeline', 'macro|ava@example.com', 'artifact');
