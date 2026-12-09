-- Why the guest refused a runtime update: `RuntimeRefusal`'s string form
-- (`teammate_guest_protocol`), set only on a 'refused' outcome. A refusal the
-- control plane made itself (the computer asleep, a guest that can't update)
-- has none, so the check is one-way. Values are not listed: a guest that
-- learns a new reason must not fail the write that records its outcome.
-- The column is nullable without a default, so nothing is rewritten; the
-- check is added NOT VALID and validated by the next migration.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update
    ADD COLUMN refusal TEXT,
    ADD CONSTRAINT agent_runtime_update_refusal_check
        CHECK (refusal IS NULL OR outcome = 'refused') NOT VALID;
