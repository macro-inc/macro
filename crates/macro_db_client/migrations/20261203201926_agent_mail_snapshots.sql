-- The foreign keys to "User" and comms_channels briefly lock them against
-- writes; don't queue behind a long transaction.
SET LOCAL lock_timeout = '5s';

-- A server-checked snapshot of one message in an agent teammate's mailbox,
-- shown as a card in a channel the agent posted it to. Agent mail has no
-- Macro email thread, so the card reads this row; code fills it from the
-- agent's own mailbox, never the model. Every string is capped by the code
-- that writes it. One per agent, message and channel: a retry finds the row.
-- Rows go with the agent's account or the channel.
CREATE TABLE agent_mail_snapshots (
    id UUID PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES "User"(id) ON DELETE CASCADE,
    channel_id UUID NOT NULL REFERENCES comms_channels(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    subject TEXT NOT NULL,
    from_address TEXT NOT NULL,
    to_addresses TEXT[] NOT NULL,
    sent_at TIMESTAMPTZ,
    excerpt TEXT NOT NULL,
    attachment_count INTEGER NOT NULL CHECK (attachment_count >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (user_id, message_id, channel_id)
);

-- Deleting a channel cascades here by channel_id.
CREATE INDEX agent_mail_snapshots_channel_id_idx ON agent_mail_snapshots (channel_id);
