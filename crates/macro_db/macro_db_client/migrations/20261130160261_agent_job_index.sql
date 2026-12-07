-- A read-only index of each agent teammate's jobs, for the owner's dashboard.
-- The jobs themselves are files in the agent's repository
-- (state/jobs/<job id>.json on main); agent_git rebuilds a repo's rows from
-- them after every accepted push, so nothing else writes here and a lost row
-- heals on the next push. blob_sha is the digest's git blob, so a push only
-- re-reads the digests that changed. The repo's rows go with its repo.
-- The foreign key to agent_repos briefly locks it against writes; don't queue
-- behind a long transaction.
SET LOCAL lock_timeout = '5s';

CREATE TABLE agent_job_index (
    agent_user_id TEXT NOT NULL REFERENCES agent_repos (agent_user_id) ON DELETE CASCADE,
    job_id TEXT NOT NULL,
    blob_sha TEXT NOT NULL,
    commit_sha TEXT NOT NULL,
    label TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'blocked', 'done', 'failed', 'cancelled')),
    blocker_text TEXT,
    last_report_kind TEXT CHECK (last_report_kind IN ('milestone', 'blocker', 'final')),
    last_report_text TEXT,
    last_report_at TIMESTAMPTZ,
    macro_task_id TEXT,
    cost_usd DOUBLE PRECISION,
    queued_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    indexed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (agent_user_id, job_id)
);

-- "Who needs me": the blocked and running jobs of many teammates at once.
CREATE INDEX agent_job_index_open ON agent_job_index (agent_user_id, status, queued_at)
    WHERE status IN ('queued', 'running', 'blocked');
