-- Template versioning: a template's version goes up each time its author
-- republishes a changed snapshot, and each routine activated from a template
-- remembers the version it was created from (or last accepted) and the latest
-- version its owner chose to ignore. Every column is new and nullable or has a
-- constant default, so each ALTER only changes the catalog.
SET LOCAL lock_timeout = '5s';

ALTER TABLE scheduled_action_template
    ADD COLUMN IF NOT EXISTS version BIGINT NOT NULL DEFAULT 1;

-- NULL on routines activated before versions existed means version 1.
ALTER TABLE scheduled_action
    ADD COLUMN IF NOT EXISTS template_version BIGINT,
    ADD COLUMN IF NOT EXISTS template_ignored_version BIGINT;

-- Each version's snapshot, written with the share that created it, so a
-- routine's owner can compare an update with the version they last took.
-- A template shared before this table gets its current version kept on its
-- next republish.
-- Kept when the template is unshared, so sharing it again continues its
-- versions instead of starting over; removed with the source routine. The
-- foreign key's brief lock on scheduled_action finds an empty new table, so
-- there is nothing to validate.
CREATE TABLE IF NOT EXISTS scheduled_action_template_version (
    action_id UUID NOT NULL
        REFERENCES scheduled_action (id) ON DELETE CASCADE,
    version BIGINT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    trigger_config JSONB NOT NULL,
    task JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (action_id, version)
);
