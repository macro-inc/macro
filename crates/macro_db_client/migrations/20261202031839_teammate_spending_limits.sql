-- Monthly spending limits on agent teammates: each teammate's own and its
-- team's on all its teammates, and when a teammate reached one each month.
-- What a teammate spends is its model usage at API prices in ai_usage, in
-- US cents. Work its wakes started before the
-- limit was reached may finish; later wakes wait until the month ends or a
-- limit is raised. See crates/teammate_billing (spending.rs).
SET LOCAL lock_timeout = '3s';

CREATE TABLE teammate_budget (
    agent_user_id TEXT PRIMARY KEY REFERENCES "User" (id) ON DELETE CASCADE,
    -- US cents.
    monthly_limit_minor BIGINT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT teammate_budget_positive CHECK (monthly_limit_minor > 0)
);

CREATE TABLE teammate_team_budget (
    team_id UUID PRIMARY KEY REFERENCES team (id) ON DELETE CASCADE,
    -- US cents.
    monthly_limit_minor BIGINT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT teammate_team_budget_positive CHECK (monthly_limit_minor > 0)
);

CREATE TABLE teammate_budget_reached (
    agent_user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    -- The month's first day (UTC).
    month DATE NOT NULL,
    reached_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (agent_user_id, month)
);

-- The month's first refusal, told on the teammate's work log.
ALTER TYPE teammate_work_log_kind ADD VALUE 'budget_reached';
