-- no-transaction
-- Drop an invalid index before retrying an interrupted build.
CREATE INDEX CONCURRENTLY idx_property_options_public_catalog
ON property_options (property_definition_id, display_order, id)
WHERE task_status_scope IS NULL OR task_status_scope = 'system';
