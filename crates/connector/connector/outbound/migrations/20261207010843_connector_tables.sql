-- The connector service's own database (not macrodb). Every ID comes from the
-- application: connection and session IDs from the core's `Ids`, outbox and
-- audit IDs from `macro_uuid`. Nothing here calls uuidv7() (prod may run
-- Postgres 14). Times are Unix seconds (bigint), as the ports pass them; the
-- `*_at timestamptz` columns are bookkeeping for operators only.

-- One row per connected account. `sealed` is the credential as the Vault
-- sealed it (bound to user and connection); this table never sees plaintext.
CREATE TABLE connections (
    id text PRIMARY KEY,
    user_id text NOT NULL,
    provider text NOT NULL,
    account_id text NOT NULL,
    account_label text NOT NULL,
    scopes text[] NOT NULL,
    status text NOT NULL CHECK (status IN ('active', 'needs_reauth')),
    config jsonb NOT NULL,
    sealed bytea NOT NULL,
    client_id text,
    expires_at bigint,
    version bigint NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

-- `upsert`'s conflict target (a reconnect keeps its ID); its `user_id` prefix
-- also serves `list`.
CREATE UNIQUE INDEX connections_user_provider_account
    ON connections (user_id, provider, account_id);

-- `expiring`: active rows by expiry, oldest first.
CREATE INDEX connections_expiring
    ON connections (expires_at, id)
    WHERE status = 'active' AND expires_at IS NOT NULL;

-- One row per connect flow. `state` is the FlowState sealed by the repo with
-- the session ID as associated data. `outcome` is NULL while pending, else the
-- SessionOutcome as JSON.
CREATE TABLE sessions (
    id text PRIMARY KEY,
    user_id text NOT NULL,
    target jsonb NOT NULL,
    scopes text[] NOT NULL,
    callback_url text NOT NULL,
    state bytea NOT NULL,
    expires_at bigint NOT NULL,
    outcome jsonb,
    created_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz
);

-- `overdue`: pending sessions by expiry.
CREATE INDEX sessions_overdue
    ON sessions (expires_at)
    WHERE outcome IS NULL;

-- Every OAuth client the service registered dynamically at an authorization
-- server, current or replaced (replaced ones still back live grants).
-- `secret` is sealed with the issuer and client ID as associated data; NULL
-- for a public client.
CREATE TABLE oauth_clients (
    issuer text NOT NULL,
    client_id text NOT NULL,
    secret bytea,
    auth text NOT NULL CHECK (auth IN ('basic', 'post', 'none')),
    current boolean NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (issuer, client_id)
);

-- At most one current client per issuer; `put_if_absent` races on it.
CREATE UNIQUE INDEX oauth_clients_current
    ON oauth_clients (issuer)
    WHERE current;

-- Events waiting for (or done with) delivery to Macro's webhook. `body` is
-- the exact JSON that is signed and sent, so a retry signs the same bytes.
-- `seq` only orders rows (macro_uuid's v7 IDs don't order within a
-- millisecond); `id` is the event's identity, sent as `connector-event-id`.
-- `trace_parent`/`trace_state` are the publishing span's W3C trace context,
-- so the delivery joins the trace of the change that caused it.
CREATE TABLE event_outbox (
    id uuid PRIMARY KEY,
    seq bigint GENERATED ALWAYS AS IDENTITY,
    connection_id text NOT NULL,
    kind text NOT NULL,
    body text NOT NULL,
    trace_parent text,
    trace_state text,
    created_at bigint NOT NULL,
    attempts integer NOT NULL DEFAULT 0,
    next_attempt_at bigint NOT NULL,
    last_error text,
    delivered_at bigint,
    gave_up_at bigint
);

-- Delivery picks due rows...
CREATE INDEX event_outbox_due
    ON event_outbox (next_attempt_at)
    WHERE delivered_at IS NULL AND gave_up_at IS NULL;

-- ...and skips a row while an earlier one for its connection is undelivered,
-- so Macro sees one connection's events in order.
CREATE INDEX event_outbox_pending_by_connection
    ON event_outbox (connection_id, seq)
    WHERE delivered_at IS NULL AND gave_up_at IS NULL;

-- One row per proxied call: who called what, never bodies or tokens. Write
-- only (no port reads it), so it carries no index beyond its key.
CREATE TABLE audit_log (
    id uuid PRIMARY KEY,
    seq bigint GENERATED ALWAYS AS IDENTITY,
    at bigint NOT NULL,
    user_id text NOT NULL,
    connection_id text NOT NULL,
    provider text NOT NULL,
    method text NOT NULL,
    host text NOT NULL,
    path text NOT NULL,
    status integer NOT NULL
);
