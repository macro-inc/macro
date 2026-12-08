SET LOCAL lock_timeout = '5s';

-- Constant defaults keep existing records Team without rewriting either table.
-- Creator attribution is deliberately unknown for records created before this
-- schema; mail provenance is the other way to establish eligibility.
ALTER TABLE crm_companies
    ADD COLUMN visibility TEXT NOT NULL DEFAULT 'team',
    ADD COLUMN user_id TEXT,
    ADD COLUMN created_by TEXT,
    ADD CONSTRAINT crm_companies_visibility_valid CHECK (
        visibility = 'team' OR (visibility = 'private' AND user_id IS NOT NULL)
    ) NOT VALID,
    ADD CONSTRAINT crm_companies_visibility_owner_fk
        FOREIGN KEY (user_id) REFERENCES "User" (id) NOT VALID,
    ADD CONSTRAINT crm_companies_created_by_fk
        FOREIGN KEY (created_by) REFERENCES "User" (id) ON DELETE SET NULL NOT VALID;

-- A contact keeps its explicit setting. Its parent's private scope is also
-- required on reads, so restoring a company cannot publish a private person.
ALTER TABLE crm_contacts
    ADD COLUMN visibility TEXT NOT NULL DEFAULT 'team',
    ADD COLUMN user_id TEXT,
    ADD COLUMN created_by TEXT,
    ADD CONSTRAINT crm_contacts_visibility_valid CHECK (
        visibility = 'team' OR (visibility = 'private' AND user_id IS NOT NULL)
    ) NOT VALID,
    ADD CONSTRAINT crm_contacts_visibility_owner_fk
        FOREIGN KEY (user_id) REFERENCES "User" (id) NOT VALID,
    ADD CONSTRAINT crm_contacts_created_by_fk
        FOREIGN KEY (created_by) REFERENCES "User" (id) ON DELETE SET NULL NOT VALID;
