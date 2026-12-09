-- no-transaction
-- Supports recent-row search across accessible database tables ordered by
-- (updated_at DESC, id DESC) without scanning every row of a table.
-- If a concurrent build is interrupted, drop the invalid index before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_database_rows_table_updated_cursor
    ON database_rows (table_id, updated_at DESC, id DESC);
