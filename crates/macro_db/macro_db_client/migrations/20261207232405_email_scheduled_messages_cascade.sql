-- The routine run's cascade of the request that queued a send, restored by
-- the send worker so the mail it sends and the events it publishes stay part
-- of the run's chain. Nullable with no default: a catalog change only.
SET LOCAL lock_timeout = '3s';
ALTER TABLE email_scheduled_messages ADD COLUMN cascade JSONB;
