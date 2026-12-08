-- cascade: the stamp of the routine run that armed a once trigger, so its
-- firing continues that run's chain. automated_runs: a routine's own limit
-- on runs agents, bots and other routines start ({"kind":"per_hour","runs":n}
-- or {"kind":"never"}); NULL is the default. refusal_notified_at: when the
-- owner was last told a cycle or limit refused one of its triggers, so they
-- hear at most once a day. All nullable with no default: a catalog change
-- only, no rewrite.
SET LOCAL lock_timeout = '3s';
ALTER TABLE scheduled_action
    ADD COLUMN cascade JSONB,
    ADD COLUMN automated_runs JSONB,
    ADD COLUMN refusal_notified_at TIMESTAMPTZ;
