-- The operator rolls each release channel's runtime release out in batches
-- through agent_runtime_update rows. A rollout's rows name the channel, the
-- release version (SemVer) and the batch the computer belongs to; rows the
-- agent-runtime-update CLI records leave all three NULL. `finished_at` times
-- a busy retry's backoff and orders halting evidence after a resume.
-- `deferred_at` marks a refusal the control plane made because the computer
-- was not running at the claim: no try of the guest, which the rollout
-- neither counts toward skipping the computer nor treats as one.
-- The new columns are nullable without defaults, so nothing is rewritten;
-- the check is added NOT VALID and validated by a later migration, and the
-- rollout index is built concurrently by another.
SET LOCAL lock_timeout = '3s';

ALTER TABLE agent_runtime_update
    ADD COLUMN channel TEXT,
    ADD COLUMN release_version TEXT,
    ADD COLUMN batch SMALLINT,
    ADD COLUMN finished_at TIMESTAMPTZ,
    ADD COLUMN deferred_at TIMESTAMPTZ,
    ADD CONSTRAINT agent_runtime_update_rollout_check CHECK (
        (channel IS NULL) = (release_version IS NULL)
        AND (channel IS NULL) = (batch IS NULL)
        AND batch >= 1
    ) NOT VALID;

-- When an operator last unpaused the channel: a rollback or downtime it
-- already paused for is not evidence again after it resumes.
ALTER TABLE release_channel ADD COLUMN resumed_at TIMESTAMPTZ;
