-- no-transaction
-- Backs (user_id, link_id) keyset paging of team policy source events so
-- Step 2a and link-keyed workers remain cursor-compatible during rolling deploy.
-- Built CONCURRENTLY as the file's only statement so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass('crm_email_consent_team_user_link_idx')`
-- and drop an invalid index (`DROP INDEX CONCURRENTLY crm_email_consent_team_user_link_idx`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS crm_email_consent_team_user_link_idx
    ON crm_email_consent (team_id, user_id, link_id);
