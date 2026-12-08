-- Add discriminated team / member / shared ownership FKs backed by stored
-- generated columns and cascade indexes. Legacy team_user FKs are dropped in
-- the following metadata-only migration so team_user is never held under
-- AccessExclusiveLock during FK checks. All eight child tables are tiny
-- (<= ~250 rows in prod, <= ~50 in dev).
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '30s';

ALTER TABLE crm_email_backfill_outbox
    ADD CONSTRAINT crm_email_backfill_outbox_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_backfill_outbox_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_backfill_outbox_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;

ALTER TABLE crm_email_consent
    ADD CONSTRAINT crm_email_consent_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_consent_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_consent_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;

ALTER TABLE crm_email_policy_work
    ADD CONSTRAINT crm_email_policy_work_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_work_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_work_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;

ALTER TABLE crm_email_policy_previews
    ADD CONSTRAINT crm_email_policy_previews_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_previews_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_previews_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;

ALTER TABLE crm_email_rule_revisions
    ADD CONSTRAINT crm_email_rule_revisions_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_rule_revisions_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_rule_revisions_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;

ALTER TABLE crm_email_policy_audit
    ADD CONSTRAINT crm_email_policy_audit_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_audit_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_audit_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;

ALTER TABLE crm_email_policy_idempotency
    ADD CONSTRAINT crm_email_policy_idempotency_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_idempotency_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_policy_idempotency_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;

ALTER TABLE crm_email_thread_exclusions
    ADD CONSTRAINT crm_email_thread_exclusions_team_id_fkey
        FOREIGN KEY (team_id) REFERENCES team(id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_thread_exclusions_member_owner_fkey
        FOREIGN KEY (member_user_id, team_id) REFERENCES team_user(user_id, team_id) ON DELETE CASCADE,
    ADD CONSTRAINT crm_email_thread_exclusions_shared_owner_fkey
        FOREIGN KEY (shared_macro_id) REFERENCES promoted_shared_mailboxes(macro_id) ON DELETE CASCADE;
