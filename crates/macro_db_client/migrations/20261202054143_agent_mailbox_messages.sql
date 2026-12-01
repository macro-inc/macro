-- The foreign key to agent_mailboxes briefly locks it; don't queue behind a
-- long transaction.
SET LOCAL lock_timeout = '5s';

-- Every message in an agent teammate's mailbox, one row each: the index its
-- mailbox is listed and read from, without a provider call. Inbound rows are
-- written when the provider's webhook announces them (read back from the
-- provider first), outbound rows when the agent sends or replies, and older
-- mail by a backfill from the provider. Rows go with their mailbox.
--
-- Inbound rows the webhook recorded also carry the wake: the screen's
-- disposition, and for a 'wake' or 'high_risk' the outbox of the
-- mail.received event and the computer wake. A backfilled row has none of it and never wakes.
CREATE TABLE agent_mailbox_messages (
    provider_mailbox_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    user_id TEXT NOT NULL REFERENCES agent_mailboxes(user_id) ON DELETE CASCADE,
    direction TEXT NOT NULL CHECK (direction IN ('inbound', 'outbound')),
    thread_id TEXT,
    from_address TEXT NOT NULL,
    to_addresses TEXT[] NOT NULL,
    cc_addresses TEXT[] NOT NULL,
    subject TEXT NOT NULL,
    -- The body's first line, at most 160 characters.
    preview TEXT NOT NULL,
    text_body TEXT,
    -- When it was received (inbound) or sent (outbound).
    at TIMESTAMPTZ NOT NULL,
    injection_risk TEXT NOT NULL,
    -- 'wake', 'automated' or 'high_risk' on inbound mail the webhook
    -- recorded; null otherwise. 'wake' and 'high_risk' are relayed (the
    -- agent tells its owner of high-risk mail); 'automated' never is.
    disposition TEXT,
    event_id UUID,
    traceparent TEXT,
    -- When mail.received went out; a failed wake then retries only the wake.
    published_at TIMESTAMPTZ,
    relayed_at TIMESTAMPTZ,
    attempts INTEGER NOT NULL DEFAULT 0,
    retry_after TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (provider_mailbox_id, message_id),
    CHECK ((disposition IS NULL) = (event_id IS NULL)),
    CHECK (disposition IS NULL OR direction = 'inbound')
);

-- The mailbox list: newest first, keyset-paged by (at, message_id); also the
-- cascade from agent_mailboxes.
CREATE INDEX agent_mailbox_messages_list_idx
    ON agent_mailbox_messages (user_id, at DESC, message_id DESC);

-- The relay's work: wakes not yet relayed, by when they are due.
CREATE INDEX agent_mailbox_messages_due_idx
    ON agent_mailbox_messages (retry_after)
    WHERE relayed_at IS NULL AND disposition IN ('wake', 'high_risk');

-- An agent catching up on its wakes, by event id (time-ordered UUIDv7).
CREATE INDEX agent_mailbox_messages_wakes_idx
    ON agent_mailbox_messages (user_id, event_id)
    WHERE disposition IN ('wake', 'high_risk');

-- A delivery names the provider's mailbox. agent_mailboxes has one row per
-- agent teammate, so a plain build is brief.
CREATE UNIQUE INDEX agent_mailboxes_provider_mailbox_idx
    ON agent_mailboxes (provider_mailbox_id)
    WHERE provider_mailbox_id IS NOT NULL;
