-- no-transaction
CREATE INDEX CONCURRENTLY crm_contacts_created_by_idx
    ON crm_contacts (created_by) WHERE created_by IS NOT NULL;
