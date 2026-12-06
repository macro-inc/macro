-- no-transaction
-- IMAP list-member pages seek only the owner's IMAP contacts. Reads keep the
-- list key literal so other lists' plans are unchanged.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY contact_inbox_members_imap_idx`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS contact_inbox_members_imap_idx
    ON contact_inbox_members (user_id, contact_user_id)
    WHERE list_key = 'imap';
