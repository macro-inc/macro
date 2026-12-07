-- What an agent teammate did, for its DM's Activity tab: rows the teammate
-- writes ("note") and rows code writes (take-over, hand-back, CAPTCHA,
-- sign-in), each linked to the entities it touched. See
-- crates/teammate_work_log.
SET LOCAL lock_timeout = '3s';

CREATE TYPE teammate_work_log_kind AS ENUM ('note', 'take_over', 'hand_back', 'captcha', 'sign_in');

CREATE TABLE teammate_work_log (
    -- Chosen by the writer, so a retried write stores one row.
    id UUID PRIMARY KEY,
    -- A teammate's log goes with its account or its team.
    agent_user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    team_id UUID NOT NULL REFERENCES team (id) ON DELETE CASCADE,
    -- The wake it was written in, when known.
    wake_id UUID,
    task_id TEXT,
    kind teammate_work_log_kind NOT NULL,
    summary TEXT NOT NULL,
    -- Small, per kind (a CAPTCHA's provider and outcome, a take-over's driver).
    detail JSONB,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT teammate_work_log_summary_length CHECK (length(summary) BETWEEN 1 AND 2000)
);

-- A teammate's log, newest first.
CREATE INDEX teammate_work_log_agent ON teammate_work_log (agent_user_id, occurred_at DESC, id DESC);

CREATE TABLE teammate_work_log_entity (
    log_id UUID NOT NULL REFERENCES teammate_work_log (id) ON DELETE CASCADE,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    PRIMARY KEY (log_id, entity_type, entity_id)
);

-- The agent whose computer a take-over drove, so the work log reads its
-- teammates' take-overs from the audit alone. Older drives have none. A new
-- nullable column without a default changes no rows.
ALTER TABLE computer_screen_drives ADD COLUMN agent_user_id TEXT;
