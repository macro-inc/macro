-- The running slots of sessions an agent opened, held to a number per owner at once
-- (agent_harness's fan-out cap). One row per such session that ever asked to run a turn;
-- it goes with its session. `claimed_at` is set while the session holds a running slot,
-- from when a turn of it was last let run until its queue empties; `waiting_since` is set
-- while a turn waits for a slot, and cleared when it gets one.
SET LOCAL lock_timeout = '5s';

CREATE TABLE agent_session_fanout_slot (
    session_id    UUID PRIMARY KEY REFERENCES agent_session (id) ON DELETE CASCADE,
    user_id       TEXT NOT NULL,
    claimed_at    TIMESTAMPTZ,
    waiting_since TIMESTAMPTZ
);

-- An owner's held slots, counted on every claim.
CREATE INDEX agent_session_fanout_slot_claimed_idx
    ON agent_session_fanout_slot (user_id, claimed_at)
    WHERE claimed_at IS NOT NULL;

-- Who waits, oldest first, for the sweep that wakes them.
CREATE INDEX agent_session_fanout_slot_waiting_idx
    ON agent_session_fanout_slot (user_id, waiting_since)
    WHERE waiting_since IS NOT NULL;
