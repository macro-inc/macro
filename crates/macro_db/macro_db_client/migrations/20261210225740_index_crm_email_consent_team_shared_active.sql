-- no-transaction
-- Backs fast team sweeps of active promoted shared-inbox consent rows in
-- revoke_orphaned_shared_inboxes_in_team without scanning member rows.
-- Built CONCURRENTLY as the file's only statement so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass('crm_email_consent_team_shared_active_idx')`
-- and drop an invalid index (`DROP INDEX CONCURRENTLY crm_email_consent_team_shared_active_idx`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS crm_email_consent_team_shared_active_idx
    ON crm_email_consent (team_id, link_id)
    WHERE owner_kind = 'shared' AND (enabled OR selected_enabled);
