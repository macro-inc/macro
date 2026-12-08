-- no-transaction
-- The CRM eligible-interactions scan (`interactions.sql`) resolves a contact's
-- earliest and latest eligible received messages (`from_contact_id = $contact`,
-- `NOT is_sent AND NOT is_draft`) ordered by `COALESCE(internal_date_ts,
-- created_at)`. `idx_email_messages_from_contact_id` has no timestamp order,
-- so heavy senders force a full heap scan of every received message. This
-- partial index bounds both forward (earliest) and backward (latest,
-- `>= last_sent_at`) received lookups to the winning rows.
--
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and CONCURRENTLY cannot run inside a transaction. No IF
-- NOT EXISTS: if an interrupted build leaves an INVALID index, the next run
-- fails on it instead of recording success. Check with
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- and drop it with DROP INDEX CONCURRENTLY before running this again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_email_messages_from_contact_received_occurred;
CREATE INDEX CONCURRENTLY idx_email_messages_from_contact_received_occurred
    ON email_messages (from_contact_id, COALESCE(internal_date_ts, created_at))
    WHERE NOT is_sent AND NOT is_draft;
