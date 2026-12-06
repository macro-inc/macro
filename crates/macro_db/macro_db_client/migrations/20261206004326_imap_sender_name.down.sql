SET LOCAL lock_timeout = '5s';

ALTER TABLE email_imap_connection_attempts
    DROP COLUMN sender_name;

ALTER TABLE email_imap_link_state
    DROP COLUMN sender_name;
