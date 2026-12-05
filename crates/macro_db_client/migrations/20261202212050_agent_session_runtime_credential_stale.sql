-- Whether the agent a runtime is running for this session still holds a Macro
-- credential the session has since replaced, so its Macro calls are rejected
-- until the runtime relaunches it. Reported by the runtime (macrod), cleared
-- when it relaunches the agent or the session binds afresh. A constant default
-- on a NOT NULL column is metadata-only, so adding it rewrites nothing.
SET LOCAL lock_timeout = '5s';
ALTER TABLE agent_session
    ADD COLUMN runtime_credential_stale boolean NOT NULL DEFAULT false;
