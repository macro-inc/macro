-- no-transaction
-- Restore and parent deletion must find sourced rows without a team-wide scan.
-- If interrupted, drop an INVALID index before retrying this migration;
-- IF NOT EXISTS alone does not repair an invalid concurrent build.
CREATE INDEX CONCURRENTLY IF NOT EXISTS crm_blocked_domains_archive_company_idx
ON crm_blocked_domains (archive_company_id) WHERE archive_company_id IS NOT NULL;
