-- no-transaction
-- "Who needs me" counts paused jobs as open too: the open-jobs index, again,
-- with `paused`, built CONCURRENTLY so pushes keep indexing. The old index
-- is dropped by the next migration. IF NOT EXISTS does not repair an INVALID
-- index left by an interrupted build: check `SELECT indisvalid FROM pg_index
-- WHERE indexrelid = to_regclass('agent_job_index_open_jobs')`, and if false
-- run `DROP INDEX CONCURRENTLY agent_job_index_open_jobs` before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS agent_job_index_open_jobs
    ON agent_job_index (agent_user_id, status, queued_at)
    WHERE status IN ('queued', 'running', 'blocked', 'paused');
