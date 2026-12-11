SET LOCAL lock_timeout = '5s';
ALTER TABLE crm_record_removals VALIDATE CONSTRAINT crm_record_removals_kind_check;
ALTER TABLE crm_blocked_domains VALIDATE CONSTRAINT crm_blocked_domains_removal_fk;
