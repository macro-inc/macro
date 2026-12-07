-- Validate separately so the scan never retains ADD COLUMN's exclusive lock.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '5min';

ALTER TABLE property_definitions
    VALIDATE CONSTRAINT property_definitions_status_type_check;
ALTER TABLE property_options
    VALIDATE CONSTRAINT property_options_status_category_check;
