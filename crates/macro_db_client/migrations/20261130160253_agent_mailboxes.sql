-- One mailbox per agent teammate, made the first time the agent uses it.
-- A row without a provider mailbox is one whose create hasn't been recorded
-- yet; every attempt creates under its create_key, so the provider makes one.
CREATE TABLE agent_mailboxes (
    user_id TEXT PRIMARY KEY REFERENCES "User"(id) ON DELETE CASCADE,
    create_key UUID NOT NULL,
    provider_mailbox_id TEXT,
    address TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((provider_mailbox_id IS NULL) = (address IS NULL))
);

-- The daily send cap: one row per send idempotency key, so a retry counts
-- once. Rows older than two days are deleted as new sends are counted, so a
-- mailbox holds at most a few dozen and the primary key serves every read.
CREATE TABLE agent_mailbox_sends (
    user_id TEXT NOT NULL REFERENCES agent_mailboxes(user_id) ON DELETE CASCADE,
    idempotency_key UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, idempotency_key)
);

