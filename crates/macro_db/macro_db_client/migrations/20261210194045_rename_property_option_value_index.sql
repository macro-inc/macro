-- Alone and right after the drop: until it commits, a duplicate option value
-- is reported under a constraint name deployed code does not recognize.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

ALTER INDEX unique_property_options_owner_string_value_sha256
    RENAME TO unique_property_options_string_value_sha256;
