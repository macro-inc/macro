-- no-transaction

-- idx_property_options_definition_owner leads with the same column, so it
-- serves every lookup this index did.
DROP INDEX CONCURRENTLY IF EXISTS idx_property_options_property_definition_id;
