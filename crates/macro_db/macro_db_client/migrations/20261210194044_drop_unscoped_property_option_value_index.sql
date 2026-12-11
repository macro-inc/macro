-- no-transaction

-- Replaced by unique_property_options_owner_string_value_sha256, which is
-- the same rule for every option that has no owner.
DROP INDEX CONCURRENTLY IF EXISTS unique_property_options_string_value_sha256;
