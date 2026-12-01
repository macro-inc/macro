-- How many agent sessions stand between a session and the person or routine whose work
-- it is: 0 when a person or a routine opened it, the acting session's depth plus one when
-- an agent opened it from a known session, and 1 when an agent opened it from a session
-- nobody recorded. Rows written before this read 0. A constant default adds the column
-- without rewriting the table.
SET LOCAL lock_timeout = '5s';

ALTER TABLE agent_session_source
    ADD COLUMN depth SMALLINT NOT NULL DEFAULT 0;
