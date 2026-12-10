-- Monotonic per-team counter bumped in the same transaction whenever a CRM
-- record loses team visibility (made private or moved under a private company).
-- Returned alongside `/crm/member-access` proofs so persisted client caches can
-- retire pre-privacy snapshots on same-team allowed-to-allowed transitions.
SET LOCAL lock_timeout = '5s';
ALTER TABLE team_crm_settings
    ADD COLUMN visibility_revision BIGINT NOT NULL DEFAULT 0;
