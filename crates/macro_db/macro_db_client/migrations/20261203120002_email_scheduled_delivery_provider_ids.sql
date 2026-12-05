-- The ids Gmail returned for a submitted send, written before the completion
-- transaction, so a worker that stops before completing leaves enough for the
-- next one to finish the send without searching Gmail. Nullable: deployed
-- workers neither read nor write them.
SET LOCAL lock_timeout = '5s';

ALTER TABLE email_scheduled_messages
    ADD COLUMN delivery_provider_id TEXT,
    ADD COLUMN delivery_provider_thread_id TEXT;
