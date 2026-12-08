SET LOCAL lock_timeout = '5s';
ALTER TABLE crm_blocked_domains VALIDATE CONSTRAINT crm_blocked_domains_archive_company_fk;
