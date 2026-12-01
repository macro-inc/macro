-- What teammates' time costs, what their owners budget, and each day's
-- reconciliation of billed time with model usage. Prices are data: a list
-- price (team_id NULL) per kind, and optional per-team overrides, each from
-- a moment on. See crates/teammate_billing.
SET LOCAL lock_timeout = '3s';

CREATE TYPE teammate_price_kind AS ENUM ('agent', 'computer');

CREATE TABLE teammate_price (
    id UUID PRIMARY KEY,
    -- NULL: the list price; otherwise the team's own.
    team_id UUID REFERENCES team (id) ON DELETE CASCADE,
    kind teammate_price_kind NOT NULL,
    rate_minor_per_hour BIGINT NOT NULL,
    currency TEXT NOT NULL,
    effective_from TIMESTAMPTZ NOT NULL,
    CONSTRAINT teammate_price_rate_nonnegative CHECK (rate_minor_per_hour >= 0),
    CONSTRAINT teammate_price_currency CHECK (currency ~ '^[A-Z]{3}$')
);

-- One price per team (or the list price) per kind from each moment.
CREATE UNIQUE INDEX teammate_price_once
    ON teammate_price (COALESCE(team_id, '00000000-0000-0000-0000-000000000000'::uuid), kind, effective_from);

-- Agent time is billed by the hour at $15; Macro-hosted computer time is
-- included for now (owner-hosted computers are never billed).
INSERT INTO teammate_price (id, team_id, kind, rate_minor_per_hour, currency, effective_from)
VALUES
    ('0193a1b2-0000-7000-8000-000000000001', NULL, 'agent', 1500, 'USD', '2026-01-01T00:00:00Z'),
    ('0193a1b2-0000-7000-8000-000000000002', NULL, 'computer', 0, 'USD', '2026-01-01T00:00:00Z');

CREATE TABLE teammate_budget (
    agent_user_id TEXT PRIMARY KEY,
    monthly_limit_minor BIGINT NOT NULL,
    currency TEXT NOT NULL,
    -- The month the owner was last told the budget was reached.
    told_month DATE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT teammate_budget_positive CHECK (monthly_limit_minor > 0)
);

CREATE TABLE teammate_billing_day (
    agent_user_id TEXT NOT NULL,
    day DATE NOT NULL,
    -- Settled wake time (segments whose entry is written), the minutes those
    -- entries should hold, and the minutes they do: equal when nothing drifted.
    segment_seconds BIGINT NOT NULL,
    expected_entry_minutes BIGINT NOT NULL,
    entry_minutes BIGINT NOT NULL,
    computer_minutes BIGINT NOT NULL,
    -- The brain's model usage that day (ai_usage), and the rows that name no
    -- wake the ledger knows.
    usage_rows BIGINT NOT NULL,
    unmatched_usage_rows BIGINT NOT NULL,
    model_cost DOUBLE PRECISION NOT NULL,
    computed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (agent_user_id, day)
);

