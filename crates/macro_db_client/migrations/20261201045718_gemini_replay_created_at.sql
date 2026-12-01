SET LOCAL lock_timeout = '1s';
SET LOCAL statement_timeout = '5s';

-- When a turn's private Gemini replay state was saved, for retention. Rows
-- from before this column read the time it was added. now() is evaluated
-- once here, so adding the column does not rewrite the table.
ALTER TABLE agent_session_gemini_4_replay
    ADD COLUMN created_at timestamptz NOT NULL DEFAULT now();
