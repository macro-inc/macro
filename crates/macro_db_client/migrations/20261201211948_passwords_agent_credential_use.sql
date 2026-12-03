SET LOCAL lock_timeout = '2s';

-- Where and how agents may send an item's value as a credential: hosts and
-- scheme, pinned by an agent at store or first fetch and cleared only by a
-- human. A column, not metadata or grant JSON: deployed binaries reject
-- unknown fields there, and they leave this column alone when they save.
ALTER TABLE password_item_entities ADD COLUMN credential_use JSONB;

-- Each credential fetch is an agent audit entry naming the item version read,
-- attributed to a wake or to the agent process's run. The widened action CHECK
-- is validated by the next migration without blocking writes.
ALTER TABLE password_activity
    ADD COLUMN item_version INTEGER,
    ADD COLUMN run_id UUID,
    DROP CONSTRAINT password_activity_action_check,
    ADD CONSTRAINT password_activity_action_check CHECK (action IN (
        'create','update','delete','reveal','copy','share','totp_setup','totp_remove','totp_code',
        'agent_search_hit','agent_disclose','agent_totp_code','agent_create','agent_update',
        'agent_totp_setup','agent_access_request','agent_access_approve','agent_access_deny',
        'agent_access_revoke','agent_credential_fetch'
    )) NOT VALID;

-- Committed hints to an agent that an item it may use as a credential changed
-- or that its access ended, so its runtime drops a cached value at once. They
-- grant nothing. Separate from the request outbox, whose deployed readers
-- require a request id and a request status.
CREATE TABLE password_agent_credential_events (
    id UUID PRIMARY KEY,
    team_id UUID NOT NULL,
    item_id UUID NOT NULL,
    agent_user_id TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    retry_after TIMESTAMPTZ NOT NULL DEFAULT '-infinity',
    delivered_at TIMESTAMPTZ,
    FOREIGN KEY (team_id, item_id) REFERENCES password_item_entities(team_id, id) ON DELETE CASCADE
);
CREATE INDEX password_agent_credential_events_due ON password_agent_credential_events(retry_after, id)
    WHERE delivered_at IS NULL;
-- Item and team deletion cascade through this key.
CREATE INDEX password_agent_credential_events_item ON password_agent_credential_events(team_id, item_id);
