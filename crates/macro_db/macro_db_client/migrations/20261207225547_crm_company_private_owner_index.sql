-- no-transaction
CREATE INDEX CONCURRENTLY crm_companies_private_owner_idx
    ON crm_companies (user_id) WHERE user_id IS NOT NULL;
