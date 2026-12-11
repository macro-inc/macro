-- Each Status value stores its selected option's group and source_option_id
-- next to it, so readers match them as plain columns instead of reading
-- property_options per row: completed and closed checks (the group), and a
-- filter on a system option that also matches its catalog copies (the source).
-- Status is single-select; the facts are those of the first selected option,
-- NULL when it has none or the option is gone. Rust writers set both columns
-- in the statement that writes the value (properties_outbound::status_facts);
-- no trigger computes them.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

ALTER TABLE entity_properties
    ADD COLUMN status_option_group TEXT,
    ADD COLUMN status_source_option_id UUID;
