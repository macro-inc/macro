-- no-transaction
-- The rollout pass reads one channel's updates of one release each pass.
-- A single statement: CONCURRENTLY cannot run in a transaction. No IF NOT
-- EXISTS: a failed build leaves an INVALID index that makes the re-run fail;
-- drop it with DROP INDEX CONCURRENTLY first.
CREATE INDEX CONCURRENTLY agent_runtime_update_rollout
    ON agent_runtime_update (channel, release_version)
    WHERE channel IS NOT NULL;
