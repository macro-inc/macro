SET LOCAL lock_timeout = '5s';

-- Validation scans without holding the column addition's exclusive lock.
ALTER TABLE crm_contact_sources
    VALIDATE CONSTRAINT crm_contact_sources_team_id_not_null;

DROP PROCEDURE crm_backfill_contact_source_teams();

-- Populate statistics on team_id so team-scoped source probes choose
-- crm_contact_sources_team_link_idx immediately after creation.
ANALYZE crm_contact_sources (team_id, link_id, contact_id);
