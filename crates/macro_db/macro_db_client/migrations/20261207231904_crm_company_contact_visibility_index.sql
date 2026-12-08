-- no-transaction
CREATE INDEX CONCURRENTLY crm_contacts_company_id_id_idx
ON crm_contacts (company_id, id);
