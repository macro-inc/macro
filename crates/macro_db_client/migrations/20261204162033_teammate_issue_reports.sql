-- Problems agent teammates report about Macro: one row per thread posted to
-- the engineers' channel, so repeats of a problem within a day join its
-- thread and new threads can be rate limited. Only facts are kept, never a
-- report's text, which is in the posted message alone. A teammate's reports
-- go with its account or its team. See crates/teammate_issue_reports.
SET LOCAL lock_timeout = '3s';

CREATE TYPE teammate_issue_category AS ENUM (
    'macro_service_error',
    'empty_or_garbled_data',
    'missing_capability',
    'permission_denied',
    'external_site_blocked'
);

CREATE TABLE teammate_issue_report (
    -- The thread's first report's id, chosen by the runtime, and the id of
    -- its root message.
    id UUID PRIMARY KEY,
    -- The problem: teammate, category and capability.
    fingerprint UUID NOT NULL,
    agent_user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    team_id UUID NOT NULL REFERENCES team (id) ON DELETE CASCADE,
    category teammate_issue_category NOT NULL,
    opened_at TIMESTAMPTZ NOT NULL,
    last_reported_at TIMESTAMPTZ NOT NULL,
    -- The latest report's id, so its retry counts nothing.
    last_report_id UUID NOT NULL,
    reports INTEGER NOT NULL DEFAULT 1 CHECK (reports >= 1),
    -- Set once the root message is posted.
    posted_at TIMESTAMPTZ
);

-- A problem's open thread.
CREATE INDEX teammate_issue_report_fingerprint ON teammate_issue_report (fingerprint, opened_at DESC);
-- The rate limits: a teammate's recent threads, and everyone's.
CREATE INDEX teammate_issue_report_agent ON teammate_issue_report (agent_user_id, opened_at);
CREATE INDEX teammate_issue_report_opened ON teammate_issue_report (opened_at);
-- The team cascade.
CREATE INDEX teammate_issue_report_team ON teammate_issue_report (team_id);
