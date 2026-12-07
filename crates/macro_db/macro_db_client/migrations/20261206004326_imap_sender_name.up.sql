-- The name an IMAP inbox's owner chose for the From header of its outgoing
-- mail. NULL sends from the bare address. A connect attempt carries the name
-- until its link activates. Both tables are IMAP-only; nullable columns are
-- catalog-only changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE email_imap_link_state
    ADD COLUMN sender_name TEXT;

ALTER TABLE email_imap_connection_attempts
    ADD COLUMN sender_name TEXT;
