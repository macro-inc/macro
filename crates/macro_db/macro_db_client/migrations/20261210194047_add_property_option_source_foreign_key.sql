-- A copy points at the option it was made from. Added after its index so
-- deletes never scan for referencing rows; validated separately. With the
-- default NO ACTION, deleting an option that still has copies fails; built-in
-- Status options are never deleted.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

ALTER TABLE property_options
    ADD CONSTRAINT property_options_source_option_fk
        FOREIGN KEY (source_option_id) REFERENCES property_options (id) NOT VALID;
