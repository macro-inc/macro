SET LOCAL lock_timeout = '5s';
ALTER TABLE crm_blocked_domains ADD CONSTRAINT crm_blocked_domains_archive_company_fk
FOREIGN KEY (archive_company_id) REFERENCES crm_companies(id) ON DELETE CASCADE NOT VALID;
