-- Agent teammates paused because their payer (the agent's creator, else its
-- team's owner) is out of AI credits, and when the payer could spend again.
-- A row opens when a brain route refuses a teammate's model call for
-- credits; the harness's sweep closes it once the payer's AI standing admits
-- work again, then wakes the teammate (retried with backoff until it is
-- woken or the attempts run out). The runtime reads the closed rows as
-- `usage.restored` events. See crates/teammate_billing (credits.rs).
SET LOCAL lock_timeout = '3s';

-- Why the payer was refused (ai_billing's DenyReason).
CREATE TYPE teammate_credit_denial AS ENUM (
    'allowance_exhausted',
    'free_allowance_exhausted',
    'overage_limit_reached',
    'overage_payment_failed'
);

-- The payer's plan (ai_billing's PlanTier).
CREATE TYPE teammate_payer_plan AS ENUM (
    'free',
    'premium',
    'business',
    'max'
);

-- What let the payer spend again.
CREATE TYPE usage_restore_reason AS ENUM (
    'credits_added',
    'allowance_reset',
    'month_rolled_over'
);

CREATE TABLE teammate_credit_pause (
    -- UUIDv7, minted when the pause opens.
    id UUID PRIMARY KEY,
    -- Gone with the agent's account. The payer is not kept: the sweep asks
    -- who pays now (the creator, else the team's owner).
    agent_user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    denial teammate_credit_denial NOT NULL,
    paused_at TIMESTAMPTZ NOT NULL,
    -- The payer's plan and billing period when it paused, to tell what let
    -- them spend again; none when their standing could not be read then.
    paused_plan teammate_payer_plan,
    paused_period_start TIMESTAMPTZ,
    -- UUIDv7 minted when the pause closes: the runtime's cursor.
    restored_id UUID,
    restored_at TIMESTAMPTZ,
    reason usage_restore_reason,
    -- What the payer could still spend then, in US cents at provider cost;
    -- none when their AI isn't metered.
    remaining_minor BIGINT,
    -- Waking the teammate after the close: when it was woken, and the
    -- attempts so far, retried with backoff.
    woken_at TIMESTAMPTZ,
    wake_attempts INTEGER NOT NULL DEFAULT 0,
    last_wake_attempt_at TIMESTAMPTZ,
    CONSTRAINT teammate_credit_pause_closed CHECK (
        (restored_at IS NULL) = (restored_id IS NULL)
        AND (restored_at IS NULL) = (reason IS NULL)
        AND (restored_at IS NOT NULL OR remaining_minor IS NULL)
        AND (restored_at IS NOT NULL OR (woken_at IS NULL AND wake_attempts = 0))
    )
);

-- At most one open pause per teammate: a refusal while paused opens none.
CREATE UNIQUE INDEX teammate_credit_pause_open
    ON teammate_credit_pause (agent_user_id)
    WHERE restored_at IS NULL;

-- The runtime's read: a teammate's closed pauses after its cursor.
CREATE INDEX teammate_credit_pause_restored
    ON teammate_credit_pause (agent_user_id, restored_id)
    WHERE restored_id IS NOT NULL;

-- The sweep's wakes still owed.
CREATE INDEX teammate_credit_pause_unwoken
    ON teammate_credit_pause (last_wake_attempt_at)
    WHERE restored_at IS NOT NULL AND woken_at IS NULL;
