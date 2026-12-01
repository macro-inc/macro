-- The operator rolls each release channel's runtime release out in batches
-- through agent_runtime_update rows. A rollout's rows name the channel, the
-- release version (SemVer) and the batch the computer belongs to; rows the
-- agent-runtime-update CLI records leave all three NULL. `finished_at` times
-- a busy retry's backoff and orders halting evidence after a resume.
-- agent_runtime_update holds a few rows per computer update, so the checks'
-- scans under the ALTER's lock are short.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update
    ADD COLUMN channel TEXT,
    ADD COLUMN release_version TEXT,
    ADD COLUMN batch SMALLINT CHECK (batch >= 1),
    ADD COLUMN finished_at TIMESTAMPTZ,
    ADD CONSTRAINT agent_runtime_update_rollout_check CHECK (
        (channel IS NULL) = (release_version IS NULL)
        AND (channel IS NULL) = (batch IS NULL)
    );

-- The rollout pass reads one channel's attempts at one release each pass.
CREATE INDEX agent_runtime_update_rollout
    ON agent_runtime_update (channel, release_version)
    WHERE channel IS NOT NULL;

-- When an operator last unpaused the channel: a rollback or downtime it
-- already paused for is not evidence again after it resumes.
ALTER TABLE release_channel ADD COLUMN resumed_at TIMESTAMPTZ;
