-- Its own file so the row scan does not hold the widening migration's locks.
-- Existing rows already satisfy the strictly wider check.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '120s';

ALTER TABLE contact_inbox_members
    VALIDATE CONSTRAINT contact_inbox_members_list_key_check;
