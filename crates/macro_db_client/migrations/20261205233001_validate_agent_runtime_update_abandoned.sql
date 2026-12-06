-- Validation scans agent_runtime_update under SHARE UPDATE EXCLUSIVE, which
-- blocks neither its readers nor its writers; every existing row passes the
-- narrower check it replaces.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update VALIDATE CONSTRAINT agent_runtime_update_outcome_check;
