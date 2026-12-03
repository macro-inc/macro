-- Keep existing option IDs, labels, and ordering untouched. The new first slot
-- does not rewrite any existing option or task assignment.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

INSERT INTO property_options (
    id, property_definition_id, display_order, string_value, task_status_category
) VALUES (
    '00000001-0000-0000-0002-000000000006'::uuid,
    '00000001-0000-0000-0000-000000000002'::uuid,
    -1,
    'Backlog',
    'backlog'
);
