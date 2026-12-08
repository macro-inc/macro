-- no-transaction
CREATE INDEX CONCURRENTLY crm_companies_created_by_idx
    ON crm_companies (created_by) WHERE created_by IS NOT NULL;
