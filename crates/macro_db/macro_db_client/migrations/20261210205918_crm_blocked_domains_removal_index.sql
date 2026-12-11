-- no-transaction
-- Restore and purge must find a deletion's blocks without a team-wide scan.
-- If interrupted, drop an INVALID index before retrying this migration;
-- IF NOT EXISTS alone does not repair an invalid concurrent build.
CREATE INDEX CONCURRENTLY IF NOT EXISTS crm_blocked_domains_removal_idx
ON crm_blocked_domains (removal_id) WHERE removal_id IS NOT NULL;
