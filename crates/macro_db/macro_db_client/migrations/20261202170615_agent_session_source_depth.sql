-- How many agent sessions stand between a session and the first non-agent cause of its
-- work: the acting session's depth plus one when an agent opened it from a known session,
-- 1 when an agent or a tool opened it from a session nobody recorded, and 0 when a person
-- or a routine opened it. An agent teammate is an agent, so a session it causes or that is
-- opened for it is one step deeper (agent_trigger's fan-out depth limit counts teammates'
-- chains only). Rows written before this read 0. A constant default adds the column
-- without rewriting the table.
SET LOCAL lock_timeout = '5s';

ALTER TABLE agent_session_source
    ADD COLUMN depth SMALLINT NOT NULL DEFAULT 0;
