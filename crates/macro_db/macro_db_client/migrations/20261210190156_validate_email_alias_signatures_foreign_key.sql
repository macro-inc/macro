-- Validate the previous migration's foreign key. VALIDATE CONSTRAINT takes
-- SHARE UPDATE EXCLUSIVE on the (new) referencing table and ROW SHARE on
-- email_links, so its reads and writes continue.
SET LOCAL lock_timeout = '2s';

ALTER TABLE email_alias_signatures
    VALIDATE CONSTRAINT email_alias_signatures_link_id_fkey;
