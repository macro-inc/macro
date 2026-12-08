SET LOCAL lock_timeout = '5s';

-- Validate separately so the scans do not retain the ADD COLUMN locks.
ALTER TABLE crm_companies
    VALIDATE CONSTRAINT crm_companies_visibility_valid,
    VALIDATE CONSTRAINT crm_companies_visibility_owner_fk,
    VALIDATE CONSTRAINT crm_companies_created_by_fk;

ALTER TABLE crm_contacts
    VALIDATE CONSTRAINT crm_contacts_visibility_valid,
    VALIDATE CONSTRAINT crm_contacts_visibility_owner_fk,
    VALIDATE CONSTRAINT crm_contacts_created_by_fk;
