SET LOCAL lock_timeout = '5s';
ALTER TABLE crm_blocked_domains ADD CONSTRAINT crm_blocked_domains_removal_fk
FOREIGN KEY (removal_id) REFERENCES crm_record_removals(id) ON DELETE SET NULL NOT VALID;
