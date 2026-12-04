-- Adding nullable columns rewrites nothing; the backfill and the index
-- builds hold agent_mailbox_messages briefly (it holds agent teammates' mail
-- only). Don't queue behind a long transaction.
SET LOCAL lock_timeout = '5s';

-- Queued sends: a send or reply past a send cap is a row here, sent by the
-- relay once both caps fit. Its message_id is 'queued-<send_key>' until it
-- is sent; then it takes the provider's id, and `at` the send time.
--
-- send_state: 'queued', 'sending' (claimed by the relay, which is sending
-- it), 'sent' or 'failed' on outbound mail; NULL on inbound (and on outbound
-- rows a pod from before this migration indexed during the rollout).
-- send_at: when a queued send is due; for a 'sending' one, when its claim's
-- lease runs out and another relay may take it again. send_key: the
-- provider idempotency key it goes out under. reply_to: the provider message
-- a queued reply answers. send_error: why a failed send failed, a code,
-- never content.
ALTER TABLE agent_mailbox_messages
    ADD COLUMN send_state TEXT,
    ADD COLUMN send_at TIMESTAMPTZ,
    ADD COLUMN send_key UUID,
    ADD COLUMN reply_to TEXT,
    ADD COLUMN send_attempts INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN send_error TEXT,
    ADD CONSTRAINT agent_mailbox_messages_send_state_check
        CHECK (send_state IN ('queued', 'sending', 'sent', 'failed')) NOT VALID,
    ADD CONSTRAINT agent_mailbox_messages_send_state_outbound_check
        CHECK (send_state IS NULL OR direction = 'outbound') NOT VALID,
    ADD CONSTRAINT agent_mailbox_messages_queued_check
        CHECK (
            send_state IS NULL
            OR send_state NOT IN ('queued', 'sending')
            OR (send_at IS NOT NULL AND send_key IS NOT NULL)
        ) NOT VALID;

UPDATE agent_mailbox_messages
SET send_state = 'sent'
WHERE direction = 'outbound' AND send_state IS NULL;

-- The relay's work: queued sends by when they are due, and sends whose
-- claim's lease ran out (a relay that stopped mid-send).
CREATE INDEX agent_mailbox_messages_queued_due_idx
    ON agent_mailbox_messages (send_at)
    WHERE send_state IN ('queued', 'sending');

-- A mailbox's queue, counted against its cap.
CREATE INDEX agent_mailbox_messages_queued_idx
    ON agent_mailbox_messages (user_id)
    WHERE send_state IN ('queued', 'sending');

-- One row per send key: a retried send finds the row it queued or sent.
CREATE UNIQUE INDEX agent_mailbox_messages_send_key_idx
    ON agent_mailbox_messages (user_id, send_key)
    WHERE send_key IS NOT NULL;
