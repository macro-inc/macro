-- no-transaction
-- The drain no longer orders by created_at; calendar_sync_outbox_armed_idx
-- serves it, and nothing else reads this index. Dropped CONCURRENTLY so writers
-- to the table are not blocked. Must stay a single statement.
DROP INDEX CONCURRENTLY IF EXISTS calendar_sync_outbox_unpublished_idx;
