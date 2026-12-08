-- Validates without blocking writes (SHARE UPDATE EXCLUSIVE); every existing
-- row has all three columns NULL.
SET LOCAL lock_timeout = '3s';
ALTER TABLE agent_session_source VALIDATE CONSTRAINT agent_session_source_cascade_whole;
