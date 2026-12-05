-- The foreign key to "User" briefly locks it against writes; don't queue
-- behind a long transaction.
SET LOCAL lock_timeout = '5s';

-- One mailbox per agent teammate, made the first time the agent uses it.
-- A row without a provider mailbox is one whose create hasn't been recorded
-- yet; every attempt creates under its create_key, so the provider makes one.
-- It is ready once the provider's hourly send cap is set.
CREATE TABLE agent_mailboxes (
    user_id TEXT PRIMARY KEY REFERENCES "User"(id) ON DELETE CASCADE,
    create_key UUID NOT NULL,
    provider_mailbox_id TEXT,
    address TEXT,
    ready BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((provider_mailbox_id IS NULL) = (address IS NULL)),
    CHECK (NOT ready OR provider_mailbox_id IS NOT NULL)
);

-- The daily send cap: one row per send idempotency key, so a retry counts
-- once. Rows older than two days are deleted as new sends are counted, so a
-- mailbox holds at most two days of capped sends and the primary key serves
-- every read.
CREATE TABLE agent_mailbox_sends (
    user_id TEXT NOT NULL REFERENCES agent_mailboxes(user_id) ON DELETE CASCADE,
    idempotency_key UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, idempotency_key)
);

