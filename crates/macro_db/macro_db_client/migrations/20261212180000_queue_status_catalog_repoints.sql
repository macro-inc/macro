SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

-- Catalogs whose tasks may still hold the built-in Status options the catalog
-- now has copies of. A catalog's first edit to a built-in adds its row; the
-- document storage service moves the tasks in small batches, then deletes it.
-- Readers already show a task's built-in as its catalog's copy, so nothing
-- waits on a row.
CREATE TABLE status_catalog_repoints (
    id UUID PRIMARY KEY,
    owner_user_id TEXT,
    owner_team_id UUID,
    requested_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- A worker that stops mid-run leaves its claim to expire.
    claimed_until TIMESTAMPTZ,
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_error TEXT,
    -- The W3C trace context of the edit that queued the row.
    trace_parent TEXT,
    CONSTRAINT status_catalog_repoints_one_owner
        CHECK ((owner_user_id IS NULL) <> (owner_team_id IS NULL))
);

-- One row per catalog, keyed like the catalog's options.
CREATE UNIQUE INDEX status_catalog_repoints_owner ON status_catalog_repoints (
    COALESCE(owner_user_id, ''),
    COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
);

CREATE INDEX status_catalog_repoints_due ON status_catalog_repoints (next_attempt_at);
