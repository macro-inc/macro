SET LOCAL lock_timeout = '2s';

-- An agent teammate's ask, in a channel or DM, to approve one dangerous
-- action: what makes it dangerous, the question in its own words (untrusted
-- text, shown quoted) and optionally a screenshot of what it is about to do.
-- An addressed person approves or declines; an approval authorizes one action
-- and is spent by setting used_at. At most one open request per agent,
-- channel, danger and question; an open request past expires_at is expired,
-- marked lazily.
CREATE TABLE agent_approval_requests (
    id UUID PRIMARY KEY,
    team_id UUID NOT NULL REFERENCES team(id) ON DELETE CASCADE,
    agent_user_id TEXT NOT NULL,
    channel_id UUID NOT NULL,
    danger TEXT NOT NULL CHECK (danger IN (
        'payment','send_money','delete_data','irreversible_submit',
        'share_secret','post_publicly','accept_terms',
        'contact_outsider'
    )),
    purpose TEXT NOT NULL CHECK (char_length(purpose) BETWEEN 1 AND 500),
    screenshot_file_id TEXT CHECK (char_length(screenshot_file_id) BETWEEN 1 AND 200),
    screenshot_width INTEGER CHECK (screenshot_width > 0),
    screenshot_height INTEGER CHECK (screenshot_height > 0),
    addressed_to TEXT[] NOT NULL CHECK (cardinality(addressed_to) BETWEEN 1 AND 20),
    status TEXT NOT NULL CHECK (status IN ('open','approved','declined','expired')),
    answered_by TEXT,
    answered_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    CHECK (
        (screenshot_file_id IS NULL) = (screenshot_width IS NULL)
        AND (screenshot_file_id IS NULL) = (screenshot_height IS NULL)
    ),
    CHECK ((answered_by IS NOT NULL) = (status IN ('approved','declined'))),
    CHECK ((answered_by IS NULL) = (answered_at IS NULL)),
    CHECK (used_at IS NULL OR status = 'approved')
);
CREATE UNIQUE INDEX agent_approval_requests_open
    ON agent_approval_requests(agent_user_id, channel_id, danger, purpose)
    WHERE status = 'open';
-- Team deletion cascades through this key.
CREATE INDEX agent_approval_requests_team ON agent_approval_requests(team_id);

-- Committed request facts awaiting delivery on macro.agent_approvals:
-- 'created' announces the ask in its channel, 'answered' wakes the agent.
-- They grant nothing; payloads are read from the request at delivery.
CREATE TABLE agent_approval_request_events (
    id UUID PRIMARY KEY,
    request_id UUID NOT NULL REFERENCES agent_approval_requests(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('created','answered')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    retry_after TIMESTAMPTZ NOT NULL DEFAULT '-infinity',
    delivered_at TIMESTAMPTZ
);
CREATE INDEX agent_approval_request_events_due
    ON agent_approval_request_events(retry_after, id)
    WHERE delivered_at IS NULL;
-- Request and team deletion cascade through this key.
CREATE INDEX agent_approval_request_events_request
    ON agent_approval_request_events(request_id);
