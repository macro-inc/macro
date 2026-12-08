-- no-transaction
CREATE INDEX CONCURRENTLY crm_contacts_private_company_idx
ON crm_contacts (company_id) WHERE visibility = 'private';
