-- A guest that cannot drain in time, or is pausing, restarting, landing or
-- frozen, ends 'busy'; a head the bundle cannot run ends 'incompatible'.
-- The table holds one row per dev update request, so the check's scan
-- under the ALTER's lock is short.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update
    DROP CONSTRAINT agent_runtime_update_outcome_check,
    ADD CONSTRAINT agent_runtime_update_outcome_check CHECK (outcome IN (
        'applied', 'refused', 'rolled_back', 'rollback_failed', 'expired',
        'needs_operator', 'busy', 'incompatible'
    ));
