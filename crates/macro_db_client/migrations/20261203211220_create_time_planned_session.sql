-- A person's plan to work on a task over a span: private to that person, and never
-- logged time (that is time_entry). The foreign keys briefly lock "Document" and
-- "User" against writes; keep this file short.
SET LOCAL lock_timeout = '3s';

CREATE TABLE time_planned_session (
    id UUID PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES "Document" (id) ON DELETE CASCADE,
    -- A plan is not a record of work: it goes with the account, as time_timer does.
    user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    -- The shortest and longest span allowed are the time tracking domain's rule.
    starts_at TIMESTAMPTZ NOT NULL,
    ends_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT time_planned_session_span_ordered CHECK (ends_at > starts_at)
);

-- A person's sessions over a week or month. Carries the end and the task so the
-- overlap test reads the index only. Serves the cascade from "User".
CREATE INDEX time_planned_session_user_start
ON time_planned_session (user_id, starts_at, id) INCLUDE (ends_at, task_id);

-- One person's sessions on a task, and everyone's when the task closes. Serves the
-- cascade from "Document".
CREATE INDEX time_planned_session_task_user_start
ON time_planned_session (task_id, user_id, starts_at, id);
