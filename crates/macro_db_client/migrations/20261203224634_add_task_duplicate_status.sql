-- Add Duplicate as a canceled status without changing existing IDs or defaults.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

INSERT INTO property_options (
    id, property_definition_id, display_order, string_value, status_category
) VALUES (
    '00000001-0000-0000-0002-000000000007'::uuid,
    '00000001-0000-0000-0000-000000000002'::uuid,
    5,
    'Duplicate',
    'canceled'
);
