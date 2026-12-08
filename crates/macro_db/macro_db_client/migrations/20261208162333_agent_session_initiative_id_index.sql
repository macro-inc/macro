-- no-transaction
-- No IF NOT EXISTS: an interrupted build can leave an INVALID index. Inspect
-- pg_index and drop only that invalid index before retrying this migration.
-- Lets deleting a project find the sessions linked to it. Built before the
-- foreign key is validated, to keep the window without it short.
CREATE INDEX CONCURRENTLY idx_agent_session_initiative_id
    ON agent_session (initiative_id) WHERE initiative_id IS NOT NULL;
