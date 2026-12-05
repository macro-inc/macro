SET LOCAL lock_timeout = '5s';

ALTER TABLE email_mailbox_commands DROP COLUMN predecessor_cursor;
