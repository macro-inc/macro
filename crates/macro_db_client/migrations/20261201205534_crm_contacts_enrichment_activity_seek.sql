-- no-transaction
-- Seek a company's contacts in UUID order without scanning earlier pages.
-- An interrupted build can leave an invalid index; remove it before retrying.
CREATE INDEX CONCURRENTLY crm_contacts_enrichment_company_id_idx
    ON crm_contacts (company_id, id);
