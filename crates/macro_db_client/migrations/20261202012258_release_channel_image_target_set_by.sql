-- Who last set a release channel's image target by hand (`release-channel
-- set-image --actor`) and when: the audit of that break-glass write, kept
-- here rather than in logs. NULL: never set by hand (promotions leave
-- these as they were). release_channel holds a handful of rows; both
-- columns are nullable without defaults, so nothing is rewritten.
SET LOCAL lock_timeout = '3s';

ALTER TABLE release_channel
    ADD COLUMN image_target_set_by TEXT,
    ADD COLUMN image_target_set_at TIMESTAMPTZ;
