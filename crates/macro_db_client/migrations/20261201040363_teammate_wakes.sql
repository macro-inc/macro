-- Agent teammates' wakes as the Anthropic gateway stamps them, by the
-- server's clock: a spending limit lets a wake that was running when the
-- limit was reached finish. See crates/teammate_billing.
SET LOCAL lock_timeout = '3s';

CREATE TABLE teammate_wake (
    -- The runtime's UUIDv7 wake id, or a synthetic one per teammate per hour
    -- for model calls that name none.
    id UUID PRIMARY KEY,
    agent_user_id TEXT NOT NULL,
    team_id UUID NOT NULL,
    first_seen_at TIMESTAMPTZ NOT NULL,
    last_seen_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ,
    CONSTRAINT teammate_wake_seen_ordered CHECK (last_seen_at >= first_seen_at)
);

-- A teammate's wakes over time.
CREATE INDEX teammate_wake_agent ON teammate_wake (agent_user_id, first_seen_at);
