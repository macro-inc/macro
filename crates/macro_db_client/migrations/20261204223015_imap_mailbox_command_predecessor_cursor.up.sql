SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '5s';

-- The provider id of the last target a wide command's predecessor check
-- cleared, so the check runs one bounded page per claim instead of every
-- target at once. A nullable column is catalog-only: no table rewrite.
ALTER TABLE email_mailbox_commands ADD COLUMN predecessor_cursor TEXT;
