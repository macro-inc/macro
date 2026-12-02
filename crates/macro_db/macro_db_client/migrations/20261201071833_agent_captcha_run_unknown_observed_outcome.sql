-- An outcome kind the harness doesn't know (from a newer agent, or
-- malformed) is kept as `unknown`, with the kind the agent sent as its
-- evidence, so ending the run never fails on it. The check now asks for
-- evidence exactly on `solved` and `unknown`. Every row written so far meets
-- it (no `unknown` yet), so it is added NOT VALID: no scan under the lock.
SET LOCAL lock_timeout = '5s';
ALTER TABLE agent_captcha_runs
    DROP CONSTRAINT agent_captcha_runs_observed_evidence_only_when_solved,
    ADD CONSTRAINT agent_captcha_runs_observed_evidence_when_solved_or_unknown
        CHECK (coalesce(observed_outcome IN ('solved', 'unknown'), false) = (observed_evidence IS NOT NULL)) NOT VALID;
