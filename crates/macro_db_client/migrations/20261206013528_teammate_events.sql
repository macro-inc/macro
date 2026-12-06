-- One durable, ordered log per agent teammate of the server-side events that
-- wake it, written in the producer's own transaction. See
-- crates/teammate_events.
SET LOCAL lock_timeout = '3s';

-- An agent's cursor state. Emitting locks this row until commit, so `seq`
-- is handed out in commit order and a reader's cursor never skips a row
-- that commits late.
CREATE TABLE teammate_event_head (
    -- A teammate's log goes with its account.
    agent_user_id TEXT PRIMARY KEY REFERENCES "User" (id) ON DELETE CASCADE,
    -- The seq the next event gets; seqs start at 1.
    next_seq BIGINT NOT NULL DEFAULT 1,
    -- Every event up to this seq has been handled by the agent's computer.
    acked_seq BIGINT NOT NULL DEFAULT 0,
    acked_at TIMESTAMPTZ,
    CONSTRAINT teammate_event_head_acked_issued CHECK (acked_seq >= 0 AND acked_seq < next_seq)
);

CREATE TABLE teammate_event (
    agent_user_id TEXT NOT NULL REFERENCES teammate_event_head (agent_user_id) ON DELETE CASCADE,
    seq BIGINT NOT NULL,
    -- UUIDv7, minted by the writer: the guest's dedupe id.
    id UUID NOT NULL,
    -- The `TeammateEvent` kind, e.g. `message.posted`.
    kind TEXT NOT NULL,
    -- Chosen by the producer, so a retried emit stores one row.
    dedupe_key TEXT NOT NULL,
    -- Set for kinds where a newer event replaces an older unacked one.
    coalesce_key TEXT,
    -- Ids only, never content.
    payload JSONB NOT NULL,
    -- The producer's W3C trace context.
    traceparent TEXT,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (agent_user_id, seq),
    CONSTRAINT teammate_event_dedupe UNIQUE (agent_user_id, dedupe_key)
);

-- The unacked event a coalescing kind replaces.
CREATE INDEX teammate_event_coalesce ON teammate_event (agent_user_id, coalesce_key, seq)
    WHERE coalesce_key IS NOT NULL;

-- What asked a hibernated computer to wake, and the first asker's W3C trace
-- context, beside `wake_requested_at` and cleared with it. New nullable
-- columns without a default change no rows.
ALTER TABLE hosted_runtime
    ADD COLUMN wake_requested_cause TEXT,
    ADD COLUMN wake_requested_traceparent TEXT;
