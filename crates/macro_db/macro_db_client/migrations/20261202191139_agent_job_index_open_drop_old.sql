-- no-transaction
-- The open-jobs index without `paused`, replaced by agent_job_index_open_jobs.
DROP INDEX CONCURRENTLY IF EXISTS agent_job_index_open;
