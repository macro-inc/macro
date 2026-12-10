RESET statement_timeout;
SET LOCAL lock_timeout = '5s';

-- ShareUpdateExclusiveLock only: concurrent reads and writes continue while
-- Postgres checks that the trigger and backfill covered every row.
ALTER TABLE crm_contact_sources
    VALIDATE CONSTRAINT crm_contact_sources_team_id_not_null;

DROP PROCEDURE crm_backfill_contact_source_teams();

-- Populate planner statistics for the newly backfilled team_id column immediately
-- under the same non-blocking ShareUpdateExclusiveLock rather than waiting for autovacuum.
ANALYZE crm_contact_sources (team_id, link_id, contact_id);
