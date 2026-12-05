-- Where the work an agent session was asked to do stands, as the session's own agent reports it:
-- so people can tell a finished reply from finished work. Append only: every report adds a row,
-- and the session's current status is its row with the highest status_id.
-- The foreign key locks agent_session against writes until commit; don't queue behind a long
-- transaction on it.
SET LOCAL lock_timeout = '5s';

CREATE TABLE agent_session_status (
    status_id  BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES agent_session (id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    status     TEXT NOT NULL CHECK (status IN ('working', 'needs_you', 'done'))
);

CREATE INDEX idx_agent_session_status_session_latest
    ON agent_session_status (session_id, status_id DESC);
