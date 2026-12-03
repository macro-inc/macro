-- The running slots of sessions caused in an agent teammate's chain, held to a number per
-- teammate at once (agent_harness's fan-out cap). One row per such session that ever asked
-- to run a turn; it goes with its session, and with the teammate's account.
-- `claimed_at` is set while the session holds a running slot, from when a turn of it was
-- last let run until its queue empties; `waiting_since` is set while a turn waits for a
-- slot, and cleared when it gets one.
SET LOCAL lock_timeout = '5s';

CREATE TABLE agent_session_fanout_slot (
    session_id       UUID PRIMARY KEY REFERENCES agent_session (id) ON DELETE CASCADE,
    -- The teammate whose chain the session is in.
    user_id          TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    claimed_at       TIMESTAMPTZ,
    waiting_since    TIMESTAMPTZ
);

-- A teammate's held slots, counted on every claim.
CREATE INDEX agent_session_fanout_slot_claimed_idx
    ON agent_session_fanout_slot (user_id, claimed_at)
    WHERE claimed_at IS NOT NULL;

-- Who waits, oldest first, for the sweep that wakes them.
CREATE INDEX agent_session_fanout_slot_waiting_idx
    ON agent_session_fanout_slot (user_id, waiting_since)
    WHERE waiting_since IS NOT NULL;
