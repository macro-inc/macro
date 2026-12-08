-- Linked and unrelated inboxes layered on email_labels.sql to test
-- labels_by_thread_ids reader visibility across owned, linked, and other
-- inboxes.

INSERT INTO "macro_user" (id, username, email, stripe_customer_id)
SELECT '10000000-0000-0000-0000-000000000001', email_address, email_address, 'cus_1'
FROM email_links
WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';

INSERT INTO "macro_user" (id, username, email, stripe_customer_id)
VALUES ('10000000-0000-0000-0000-000000000002', 'linked@example.com', 'linked@example.com', 'cus_2');

INSERT INTO "User" (id, email, name, macro_user_id)
SELECT macro_id, email_address, 'User 1', '10000000-0000-0000-0000-000000000001'
FROM email_links
WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';

INSERT INTO "User" (id, email, name, macro_user_id)
VALUES ('macro|linked@example.com', 'linked@example.com', 'Linked', '10000000-0000-0000-0000-000000000002');

INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
VALUES
    ('aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'macro|linked@example.com', 'linked', 'linked@example.com', 'OUTLOOK', true, NOW(), NOW()),
    ('aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'macro|other@example.com', 'other', 'other@example.com', 'GMAIL', true, NOW(), NOW());

INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
SELECT macro_id, 'macro|linked@example.com', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb'
FROM email_links
WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa';

INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, is_read, created_at, updated_at)
VALUES
    ('66666666-6666-6666-6666-666666666666', 'thread6', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', true, false, NOW(), NOW()),
    ('77777777-7777-7777-7777-777777777777', 'thread7', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', true, false, NOW(), NOW());

INSERT INTO email_labels (id, link_id, provider_label_id, name, message_list_visibility, label_list_visibility, type, created_at)
VALUES
    ('66666666-bbbb-bbbb-bbbb-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'INBOX', 'INBOX', 'Show', 'LabelShow', 'System', NOW()),
    ('66666666-cccc-cccc-cccc-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'LinkedTag', 'LinkedCustom', 'Show', 'LabelShow', 'User', NOW()),
    ('77777777-bbbb-bbbb-bbbb-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'INBOX', 'INBOX', 'Show', 'LabelShow', 'System', NOW()),
    ('77777777-cccc-cccc-cccc-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'SecretTag', 'SecretCustom', 'Show', 'LabelShow', 'User', NOW());

INSERT INTO email_messages (id, thread_id, link_id, provider_id, created_at, updated_at)
VALUES
    ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-6666-6666-6666-666666666666', 'aaaaaaaa-aaaa-aaaa-aaaa-bbbbbbbbbbbb', 'msg6', NOW(), NOW()),
    ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-7777-7777-7777-777777777777', 'aaaaaaaa-aaaa-aaaa-aaaa-cccccccccccc', 'msg7', NOW(), NOW());

INSERT INTO email_message_labels (message_id, label_id)
VALUES
    ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-bbbb-bbbb-bbbb-666666666666'),
    ('66666666-aaaa-aaaa-aaaa-666666666666', '66666666-cccc-cccc-cccc-666666666666'),
    ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-bbbb-bbbb-bbbb-777777777777'),
    ('77777777-aaaa-aaaa-aaaa-777777777777', '77777777-cccc-cccc-cccc-777777777777');
