SET LOCAL lock_timeout = '5s';

-- Validation scans without holding the column addition's exclusive lock.
ALTER TABLE crm_contact_emails
    VALIDATE CONSTRAINT crm_contact_emails_team_id_not_null;

DROP PROCEDURE crm_backfill_contact_email_teams();

-- The new scope has no statistics until analyzed. Without this, the planner
-- can keep choosing the global email index and reject other teams' aliases.
ANALYZE crm_contact_emails (team_id, email, contact_id);
