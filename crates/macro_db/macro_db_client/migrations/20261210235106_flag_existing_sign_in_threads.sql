-- Flag the threads that already hold Macro sign-in mail; the triggers from
-- the two migrations before this one flag mail written from then on, so
-- nothing written in between is missed. The sign-in contacts come from the
-- contact domain index, their threads through the sender and recipient
-- contact indexes. Dev: 55 contacts and 3,782 threads; production: 1,025
-- contacts and 4,725 threads. One statement, locking only those rows.
-- email_threads has no triggers, so the write bumps no updated_at.
SET LOCAL lock_timeout = '5s';

WITH sign_in_contacts AS MATERIALIZED (
    SELECT id FROM email_contacts
    WHERE lower(split_part(email_address, '@', 2)) IN ('macro.com', 'macro.local')
      AND email_is_macro_sign_in_address(email_address)
), sign_in_threads AS (
    SELECT m.thread_id
    FROM sign_in_contacts c
    JOIN email_messages m ON m.from_contact_id = c.id
    UNION
    SELECT m.thread_id
    FROM sign_in_contacts c
    JOIN email_message_recipients r ON r.contact_id = c.id
    JOIN email_messages m ON m.id = r.message_id
)
UPDATE email_threads t
SET hidden_reason = 'macro_sign_in'
FROM sign_in_threads s
WHERE t.id = s.thread_id AND t.hidden_reason IS NULL;
