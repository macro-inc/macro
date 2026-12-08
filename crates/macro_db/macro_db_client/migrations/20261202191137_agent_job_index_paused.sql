-- A teammate's job can be paused: its payer is out of AI credits, and it
-- waits in its place until credits are back (`paused` in
-- packages/teammate/behavior/capabilities/jobs/digest.ts). The index accepts
-- the status. The table is small and only agent_git writes it; the new check
-- is added NOT VALID and validated, so writers wait on no full scan.
SET LOCAL lock_timeout = '5s';

ALTER TABLE agent_job_index DROP CONSTRAINT agent_job_index_status_check;

ALTER TABLE agent_job_index ADD CONSTRAINT agent_job_index_status_check
    CHECK (status IN ('queued', 'running', 'blocked', 'paused', 'done', 'failed', 'cancelled')) NOT VALID;

ALTER TABLE agent_job_index VALIDATE CONSTRAINT agent_job_index_status_check;
