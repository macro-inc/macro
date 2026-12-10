-- Alias signatures die with their inbox. The table is new and empty, so NOT
-- VALID skips nothing worth scanning; it keeps this file to the one brief
-- SHARE ROW EXCLUSIVE lock the FOREIGN KEY takes on email_links (blocking its
-- writes until the file commits). The short lock_timeout stops a queued lock
-- from stalling writers behind a long query: the migration fails and is
-- retried instead. The next migration validates it.
SET LOCAL lock_timeout = '2s';

ALTER TABLE email_alias_signatures
    ADD CONSTRAINT email_alias_signatures_link_id_fkey
    FOREIGN KEY (link_id) REFERENCES email_links (id) ON DELETE CASCADE NOT VALID;
