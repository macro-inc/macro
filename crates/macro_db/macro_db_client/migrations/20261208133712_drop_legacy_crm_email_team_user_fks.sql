-- Metadata-only drop of unconditional team_user FKs now that discriminated
-- ownership FKs (*_team_id_fkey, *_member_owner_fkey, *_shared_owner_fkey)
-- are live and verified. Zero table scans occur under team_user AccessExclusiveLock.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '30s';

ALTER TABLE crm_email_backfill_outbox
    DROP CONSTRAINT crm_email_backfill_outbox_user_id_team_id_fkey;

ALTER TABLE crm_email_consent
    DROP CONSTRAINT crm_email_consent_user_id_team_id_fkey;

ALTER TABLE crm_email_policy_work
    DROP CONSTRAINT crm_email_policy_work_user_id_team_id_fkey;

ALTER TABLE crm_email_policy_previews
    DROP CONSTRAINT crm_email_policy_previews_user_id_team_id_fkey;

ALTER TABLE crm_email_rule_revisions
    DROP CONSTRAINT crm_email_rule_revisions_user_id_team_id_fkey;

ALTER TABLE crm_email_policy_audit
    DROP CONSTRAINT crm_email_policy_audit_user_id_team_id_fkey;

ALTER TABLE crm_email_policy_idempotency
    DROP CONSTRAINT crm_email_policy_idempotency_user_id_team_id_fkey;

ALTER TABLE crm_email_thread_exclusions
    DROP CONSTRAINT crm_email_thread_exclusions_user_id_team_id_fkey;
