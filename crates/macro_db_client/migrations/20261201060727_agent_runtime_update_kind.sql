-- A runtime update can first move a fat teammate repository to the thin
-- template ('migrate'), and a plain update of a fat repository ends as
-- 'needs_migration' so the operator can queue the migrate instead. A guest
-- that cannot drain in time ends 'busy', and a head the bundle cannot run
-- ends 'incompatible'.
-- The table holds one row per dev update request, so the check's scan
-- under the ALTER's lock is short.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'update'
        CHECK (kind IN ('update', 'migrate'));

ALTER TABLE agent_runtime_update
    DROP CONSTRAINT agent_runtime_update_outcome_check,
    ADD CONSTRAINT agent_runtime_update_outcome_check CHECK (outcome IN (
        'applied', 'refused', 'rolled_back', 'rollback_failed', 'expired',
        'needs_operator', 'needs_migration', 'busy', 'incompatible'
    ));
