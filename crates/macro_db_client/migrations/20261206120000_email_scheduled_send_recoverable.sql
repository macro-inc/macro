-- Marks an immediate Send whose schedule was committed by the current API, so
-- recovery can queue it again when the queue write after the commit is lost.
-- Existing rows keep false, so legacy non-draft sends are never resurrected.
SET LOCAL lock_timeout = '5s';

ALTER TABLE email_scheduled_messages
    ADD COLUMN send_recoverable BOOLEAN NOT NULL DEFAULT FALSE;
