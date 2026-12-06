-- Nullable for existing rows and older writers. No backfill or table rewrite.
SET LOCAL lock_timeout = '5s';
ALTER TABLE comms_messages ADD COLUMN detected_language text;
ALTER TABLE email_messages ADD COLUMN detected_language text;
