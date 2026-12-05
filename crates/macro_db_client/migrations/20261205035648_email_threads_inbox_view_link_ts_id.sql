-- no-transaction
-- Inbox-view thread index with the id tiebreak, so the Focus stale read's
-- Received pages (ORDER BY latest_inbound_message_ts DESC, id DESC LIMIT n,
-- after a keyset cursor) seek to the cursor and stop at the limit, however
-- many threads share a timestamp. idx_email_threads_inbox_view_not_null
-- (link_id, latest_inbound_message_ts DESC) has no id, so a page inside a
-- tie read the whole tie and sorted it. The old index stays until a later
-- migration drops it, so a rollback still finds it.
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. If an interrupted deploy leaves an
-- INVALID index behind, IF NOT EXISTS will not rebuild it -- drop it by hand
-- and re-run. Check with:
--   SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;
-- Rollback: DROP INDEX CONCURRENTLY IF EXISTS idx_email_threads_inbox_view_link_ts_id;
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_email_threads_inbox_view_link_ts_id
    ON email_threads (link_id, latest_inbound_message_ts DESC, id DESC)
    WHERE (inbox_visible = true AND latest_inbound_message_ts IS NOT NULL);
