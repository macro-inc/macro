SET LOCAL lock_timeout = '2s';

-- An agent's ask, in a channel or DM, for a credential: what it needs, for
-- which site and why, in its own words (untrusted text, shown quoted). A
-- person answers with a vault item; no value is ever stored here. At most
-- one open request per agent, channel, need and host; an open request past
-- expires_at is expired, marked lazily.
CREATE TABLE password_agent_credential_requests (
    id UUID PRIMARY KEY,
    team_id UUID NOT NULL REFERENCES team(id) ON DELETE CASCADE,
    agent_user_id TEXT NOT NULL,
    channel_id UUID NOT NULL,
    need TEXT NOT NULL CHECK (need IN ('login','card','code','api_key')),
    host TEXT CHECK (char_length(host) BETWEEN 1 AND 253),
    purpose TEXT NOT NULL CHECK (char_length(purpose) BETWEEN 1 AND 500),
    addressed_to TEXT[] NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('open','answered','pending_review','declined','expired')),
    -- The item a person answered with; it may be deleted later.
    item_id UUID,
    -- The vault access request a person who cannot manage the item opened.
    access_request_id UUID,
    answered_by TEXT,
    answered_at TIMESTAMPTZ,
    -- The wake the agent asked in; a request a person opens for it carries it.
    wake_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    CHECK ((item_id IS NOT NULL) = (status IN ('answered','pending_review'))),
    CHECK ((access_request_id IS NOT NULL) = (status = 'pending_review')),
    CHECK ((answered_by IS NOT NULL) = (status IN ('answered','pending_review','declined'))),
    CHECK ((answered_by IS NULL) = (answered_at IS NULL))
);
CREATE UNIQUE INDEX password_agent_credential_requests_open
    ON password_agent_credential_requests(team_id, agent_user_id, channel_id, need, COALESCE(host, ''))
    WHERE status = 'open';
-- New-request rate limit: one agent's requests in a team within the window.
CREATE INDEX password_agent_credential_requests_rate
    ON password_agent_credential_requests(team_id, agent_user_id, created_at);
-- A card awaiting review is settled when its vault access request is.
CREATE INDEX password_agent_credential_requests_review
    ON password_agent_credential_requests(access_request_id)
    WHERE status = 'pending_review';

-- Committed request facts awaiting delivery on macro.passwords: 'created'
-- announces the ask to its channel, 'answered' hints the agent. They grant
-- nothing; payloads are read from the request at delivery.
CREATE TABLE password_agent_credential_request_events (
    id UUID PRIMARY KEY,
    request_id UUID NOT NULL REFERENCES password_agent_credential_requests(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('created','answered')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    retry_after TIMESTAMPTZ NOT NULL DEFAULT '-infinity',
    delivered_at TIMESTAMPTZ,
    -- The W3C trace context of the request that enqueued it, so delivery
    -- stays in that trace.
    traceparent TEXT CHECK (char_length(traceparent) <= 128)
);
CREATE INDEX password_agent_credential_request_events_due
    ON password_agent_credential_request_events(retry_after, id)
    WHERE delivered_at IS NULL;
-- Request and team deletion cascade through this key.
CREATE INDEX password_agent_credential_request_events_request
    ON password_agent_credential_request_events(request_id);

-- An answer made from a channel card is audited with where it was made. The
-- CHECKs are validated by the next migration without blocking writes.
ALTER TABLE password_activity
    ADD COLUMN source TEXT,
    ADD COLUMN channel_id UUID,
    ADD CONSTRAINT password_activity_source_check CHECK (source IN ('channel_card')) NOT VALID,
    ADD CONSTRAINT password_activity_source_channel_check
        CHECK ((source IS NULL) = (channel_id IS NULL)) NOT VALID;
