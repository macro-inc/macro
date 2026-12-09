-- no-transaction
-- Partial trigram index for case-insensitive substring search over database row
-- string cells scoped by property_definition_id. btree_gin is created by
-- 20260311180000 and pg_trgm by 20260106165331.
-- If a concurrent build is interrupted, drop the invalid index before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_ep_database_row_string_value_trgm
    ON entity_properties
    USING gin (property_definition_id, (values ->> 'value') gin_trgm_ops)
    WHERE entity_type = 'DATABASE_ROW' AND (values ->> 'type') = 'String';
