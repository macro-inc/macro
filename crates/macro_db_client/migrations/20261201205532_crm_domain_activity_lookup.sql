-- no-transaction
-- Seek tracked companies for one enriched domain without scanning other teams.
-- An interrupted concurrent build can leave an invalid index; drop that index
-- before retrying this migration rather than skipping the build.
CREATE INDEX CONCURRENTLY crm_domains_activity_domain_company_idx
    ON crm_domains (LOWER(domain), company_id);
