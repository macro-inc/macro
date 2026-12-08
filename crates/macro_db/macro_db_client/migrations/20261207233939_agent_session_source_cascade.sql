-- The routine run's cascade a session's work is part of, when a run opened
-- it or a run's change did (an @mention, a task assignment): the session's
-- tokens sign it, so what the session's writes trigger knows which run
-- started them. All three set together, or none. Nullable with no default:
-- a catalog change only; the check is validated in the next migration.
SET LOCAL lock_timeout = '3s';
ALTER TABLE agent_session_source
    ADD COLUMN cascade_id UUID,
    ADD COLUMN cascade_run_id UUID,
    ADD COLUMN cascade_path UUID[];
ALTER TABLE agent_session_source ADD CONSTRAINT agent_session_source_cascade_whole
    CHECK (
        (cascade_id IS NULL) = (cascade_run_id IS NULL)
        AND (cascade_id IS NULL) = (cascade_path IS NULL)
    ) NOT VALID;
