-- Agent teammates' wakes as the brain gateways stamp them, by the
-- server's clock: a spending limit lets a wake that was running when the
-- limit was reached finish. See crates/teammate_billing.
SET LOCAL lock_timeout = '3s';

CREATE TABLE teammate_wake (
    -- The runtime's UUIDv7 wake id; a model call that names none is on no
    -- wake.
    id UUID PRIMARY KEY,
    -- A teammate's wakes go with its account or its team.
    agent_user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    team_id UUID NOT NULL REFERENCES team (id) ON DELETE CASCADE,
    first_seen_at TIMESTAMPTZ NOT NULL,
    last_seen_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ,
    CONSTRAINT teammate_wake_seen_ordered CHECK (last_seen_at >= first_seen_at)
);

-- A teammate's wakes over time.
CREATE INDEX teammate_wake_agent ON teammate_wake (agent_user_id, first_seen_at);
