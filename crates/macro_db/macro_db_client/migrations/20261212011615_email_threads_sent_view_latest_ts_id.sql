-- no-transaction
-- Sent-view thread index ordered by each thread's newest message outside
-- Trash and Junk, so a Sent search can read the newest threads of each inbox
-- (ORDER BY COALESCE(latest_non_spam_message_ts, updated_at) DESC, id DESC
-- LIMIT n, below a bound) and stop at the limit. No search hit in a thread is
-- newer than that value, so the threads read hold every Sent hit newer than
-- the last one's. idx_email_threads_sent_view_link_ts_id orders the same
-- threads by their latest sent message instead, which places a thread whose
-- newest message is a received reply too low. Same key as
-- idx_email_threads_calendar_view, partial on the Sent predicate. Search reads
-- it only once pg_index shows it valid and ready.
--
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and CONCURRENTLY cannot run inside a transaction. No IF
-- NOT EXISTS and no lock_timeout: a lock timeout in a later phase of the build
-- would itself leave an INVALID index, and IF NOT EXISTS would then record
-- success over it. If an interrupted build leaves an INVALID index, the next
-- run fails on it instead. Check with
--   SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass('idx_email_threads_sent_view_latest_ts_id');
-- and if false run DROP INDEX CONCURRENTLY idx_email_threads_sent_view_latest_ts_id
-- before running migrations again.
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_email_threads_sent_view_latest_ts_id;
CREATE INDEX CONCURRENTLY idx_email_threads_sent_view_latest_ts_id
    ON email_threads (link_id, (COALESCE(latest_non_spam_message_ts, updated_at)) DESC, id DESC)
    WHERE latest_outbound_message_ts IS NOT NULL;
