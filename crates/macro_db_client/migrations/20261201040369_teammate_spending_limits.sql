-- Monthly spending limits on agent teammates: each teammate's own and its
-- team's on all its teammates, and when a teammate reached one each month.
-- What a teammate spends is its usage at API prices in ai_usage (its model
-- calls, and its computer's minutes). Work its wakes started before the
-- limit was reached may finish; later wakes wait until the month ends or a
-- limit is raised. See crates/teammate_billing (spending.rs).
SET LOCAL lock_timeout = '3s';

CREATE TABLE teammate_budget (
    agent_user_id TEXT PRIMARY KEY,
    monthly_limit_minor BIGINT NOT NULL,
    currency TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT teammate_budget_positive CHECK (monthly_limit_minor > 0),
    CONSTRAINT teammate_budget_currency CHECK (currency ~ '^[A-Z]{3}$')
);

CREATE TABLE teammate_team_budget (
    team_id UUID PRIMARY KEY REFERENCES team (id) ON DELETE CASCADE,
    monthly_limit_minor BIGINT NOT NULL,
    currency TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT teammate_team_budget_positive CHECK (monthly_limit_minor > 0),
    CONSTRAINT teammate_team_budget_currency CHECK (currency ~ '^[A-Z]{3}$')
);

CREATE TABLE teammate_budget_reached (
    agent_user_id TEXT NOT NULL,
    -- The month's first day (UTC).
    month DATE NOT NULL,
    reached_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (agent_user_id, month)
);

-- A team's teammates over a month, removed ones included.
CREATE INDEX teammate_wake_team ON teammate_wake (team_id, first_seen_at);
