-- Agent teammates' wakes as the Anthropic gateway stamps them, by the
-- server's clock, and the segments that bill their time: the wall-clock
-- union of a teammate's wakes, each stretch once. See crates/teammate_billing.
SET LOCAL lock_timeout = '3s';

CREATE TABLE teammate_wake (
    -- The runtime's UUIDv7 wake id, or a synthetic one per teammate per hour
    -- for model calls that name none.
    id UUID PRIMARY KEY,
    agent_user_id TEXT NOT NULL,
    team_id UUID NOT NULL,
    -- The task a job works on; NULL for a reply.
    task_id TEXT,
    -- The owner's IANA zone, whose days the time counts on; UTC when NULL.
    time_zone TEXT,
    first_seen_at TIMESTAMPTZ NOT NULL,
    last_seen_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ,
    settled_at TIMESTAMPTZ,
    CONSTRAINT teammate_wake_seen_ordered CHECK (last_seen_at >= first_seen_at)
);

-- A teammate's unsettled wakes, for settling and the stamps' upsert guard.
CREATE INDEX teammate_wake_unsettled
    ON teammate_wake (agent_user_id, first_seen_at)
    WHERE settled_at IS NULL;

-- The task a teammate's replies go on, set by its runtime.
CREATE TABLE teammate_standing_task (
    agent_user_id TEXT PRIMARY KEY,
    team_id UUID NOT NULL,
    task_id TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE teammate_wake_segment (
    wake_id UUID NOT NULL REFERENCES teammate_wake (id) ON DELETE CASCADE,
    started_at TIMESTAMPTZ NOT NULL,
    ended_at TIMESTAMPTZ NOT NULL,
    agent_user_id TEXT NOT NULL,
    -- The owner's day the time counts on.
    entry_date DATE NOT NULL,
    -- The job's task; NULL for the standing task.
    job_task_id TEXT,
    -- The runtime time entry, derived from the wake and the start.
    entry_id UUID NOT NULL,
    logged_at TIMESTAMPTZ,
    -- After a failed write, when to try again.
    next_try_at TIMESTAMPTZ,
    PRIMARY KEY (wake_id, started_at),
    CONSTRAINT teammate_wake_segment_ordered CHECK (ended_at > started_at),
    -- A teammate works on one thing at a time: no stretch is billed twice.
    CONSTRAINT teammate_wake_segment_no_overlap
        EXCLUDE USING gist (agent_user_id WITH =, tstzrange(started_at, ended_at) WITH &&)
);

-- Segments whose time entry the worker still has to write.
CREATE INDEX teammate_wake_segment_pending
    ON teammate_wake_segment (started_at)
    WHERE logged_at IS NULL;

-- Teammate billing reads a computer's take-overs over a period, to take the
-- time a person drove it away from its agent's. The table is small (one row
-- per take-over), so a plain build holds its lock briefly.
CREATE INDEX computer_screen_drives_computer
    ON computer_screen_drives (computer_id, started_at);
