-- What the agent saw the page do after its CAPTCHA run, sent when it ends the
-- run: the best attempt's outcome kind (camelCase, as on the wire), and for
-- `solved` how the page showed it. Null when the agent didn't say (an older
-- agent, or a run ended by its last solve or by expiry). CapSolver's answer
-- stays on the run's solves; this is what the page did with it.
-- Both columns are null on every existing row, so the check is added
-- NOT VALID (no scan under the lock); it holds for every write from here on.
SET LOCAL lock_timeout = '5s';
ALTER TABLE agent_captcha_runs
    ADD COLUMN observed_outcome TEXT,
    ADD COLUMN observed_evidence TEXT,
    ADD CONSTRAINT agent_captcha_runs_observed_evidence_only_when_solved
        CHECK ((observed_outcome IS NOT DISTINCT FROM 'solved') = (observed_evidence IS NOT NULL)) NOT VALID;
