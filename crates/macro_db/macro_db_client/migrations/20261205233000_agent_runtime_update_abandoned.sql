-- An operator ends an update its guest never started ('abandoned',
-- `teammates_admin runtime abandon`) so it stops holding its computer. The
-- check only widens: added NOT VALID so the ALTER does not scan the table
-- under its lock, and validated by the next migration.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update
    DROP CONSTRAINT agent_runtime_update_outcome_check,
    ADD CONSTRAINT agent_runtime_update_outcome_check CHECK (outcome IN (
        'applied', 'refused', 'rolled_back', 'rollback_failed', 'expired',
        'needs_operator', 'busy', 'incompatible', 'abandoned'
    )) NOT VALID;
