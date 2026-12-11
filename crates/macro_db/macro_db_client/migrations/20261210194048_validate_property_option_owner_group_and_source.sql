-- Validate separately so the scans never hold the adding migrations' locks.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '5min';

ALTER TABLE property_options VALIDATE CONSTRAINT property_options_owner_group_source;
ALTER TABLE property_options VALIDATE CONSTRAINT property_options_source_option_fk;
