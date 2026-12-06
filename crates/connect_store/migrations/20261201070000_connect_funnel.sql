-- The connect funnel: every step a user's attempt to connect an app reaches,
-- so where people drop off is a query, not a guess. An attempt is one connect
-- session, named by a digest of its token (never the token). The workspace is
-- the vendor's, once the vendor says (Slack's team id, `T...`). No message
-- contents, arguments, or results: a step, when, and at most a reason or a
-- tool's name. Kept when a connection goes, so an install that was later
-- removed still counts as one.
CREATE TABLE funnel_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    attempt text NOT NULL,
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    external_user_id text NOT NULL,
    app_id text NOT NULL,
    step text NOT NULL CHECK (step IN (
        'started', 'sent_to_vendor', 'returned', 'installed', 'failed', 'first_tool_call'
    )),
    detail text,
    workspace_id text,
    connection_id uuid,
    at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX funnel_events_app_at ON funnel_events (app_id, at);
CREATE INDEX funnel_events_attempt ON funnel_events (attempt);
CREATE INDEX funnel_events_installed_connection
    ON funnel_events (connection_id, at DESC) WHERE step = 'installed';
-- One first tool call per attempt.
CREATE UNIQUE INDEX funnel_events_first_tool_call
    ON funnel_events (attempt) WHERE step = 'first_tool_call';
