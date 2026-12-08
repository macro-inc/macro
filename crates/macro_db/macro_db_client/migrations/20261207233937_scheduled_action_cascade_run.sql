-- One row per routine run that another run started, or was kept from
-- starting: which run started it, and the chain of routines that led there.
-- A chain's first run has no row: nothing started it. Rows go with the
-- routine started; a parent's rows outlive it on purpose (its chain view
-- shows "a deleted routine"). Growth is bounded by the cascade limits: at
-- most 100 admitted rows per chain, and refused triggers fold into one row
-- per parent run, routine and reason.
SET LOCAL lock_timeout = '3s';
CREATE TABLE scheduled_action_cascade_run (
    -- UUIDv7 from the app. A refused trigger's history record takes this id.
    id               UUID PRIMARY KEY,
    -- The chain: the id of its first run.
    cascade_id       UUID NOT NULL,
    -- The run that caused this one, and its routine. Plain pointers: that
    -- routine may be deleted while this row is still shown.
    parent_run_id    UUID NOT NULL,
    parent_action_id UUID NOT NULL,
    -- The routine started.
    action_id        UUID NOT NULL REFERENCES scheduled_action (id) ON DELETE CASCADE,
    depth            SMALLINT NOT NULL CHECK (depth BETWEEN 1 AND 8),
    -- Routines from the chain's first to the parent's.
    path             UUID[] NOT NULL CHECK (cardinality(path) = depth),
    via              TEXT NOT NULL CHECK (via IN ('event', 'run_now', 'once')),
    -- The event, for via = 'event': with action_id, an admitted run's event
    -- run key; a refusal's first event.
    event_id         UUID,
    outcome          TEXT NOT NULL
        CHECK (outcome IN ('admitted', 'cycle', 'depth', 'fan_out', 'cascade_size', 'automated_budget')),
    -- Further refused triggers folded into this row, and the last event folded.
    blocked_count    INTEGER NOT NULL DEFAULT 0 CHECK (blocked_count >= 0),
    last_event_id    UUID,
    -- The started run's id, set at its claim.
    run_id           UUID,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT scheduled_action_cascade_run_event CHECK ((via = 'event') = (event_id IS NOT NULL)),
    CONSTRAINT scheduled_action_cascade_run_started CHECK (run_id IS NULL OR outcome = 'admitted')
);

-- An admitted run's row, by its event run's key: redelivery inserts once and
-- the claim finds it. Refusals are left out, so a trigger refused once (an
-- hour's budget) and admitted on redelivery still gets its row.
CREATE UNIQUE INDEX scheduled_action_cascade_run_event_idx
    ON scheduled_action_cascade_run (action_id, event_id) WHERE outcome = 'admitted';

-- Every row of a routine, for the delete that cascades from it.
CREATE INDEX scheduled_action_cascade_run_action_idx
    ON scheduled_action_cascade_run (action_id);

-- One run's admitted children: the fan-out count and the run page's list.
CREATE INDEX scheduled_action_cascade_run_parent_idx
    ON scheduled_action_cascade_run (parent_run_id, id) WHERE outcome = 'admitted';

-- One chain: its page.
CREATE INDEX scheduled_action_cascade_run_cascade_idx
    ON scheduled_action_cascade_run (cascade_id, id);

-- One chain's admitted runs: its size, read without its refusals.
CREATE INDEX scheduled_action_cascade_run_cascade_admitted_idx
    ON scheduled_action_cascade_run (cascade_id) WHERE outcome = 'admitted';

-- A run's own row, for its chain page.
CREATE UNIQUE INDEX scheduled_action_cascade_run_run_idx
    ON scheduled_action_cascade_run (run_id) WHERE run_id IS NOT NULL;

-- Refused triggers fold into one row per parent run, routine and reason; a
-- run's refused children are read through it too.
CREATE UNIQUE INDEX scheduled_action_cascade_run_blocked_idx
    ON scheduled_action_cascade_run (parent_run_id, action_id, outcome)
    WHERE outcome <> 'admitted';
