-- Exactly five permanent system options are classified; task values never change.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

UPDATE property_definitions SET is_status = true
WHERE id = '00000001-0000-0000-0000-000000000002'::uuid;

UPDATE property_options AS options
SET status_category = statuses.category
FROM (VALUES
    ('00000001-0000-0000-0002-000000000001'::uuid, 'unstarted'),
    ('00000001-0000-0000-0002-000000000002'::uuid, 'started'),
    ('00000001-0000-0000-0002-000000000003'::uuid, 'in_review'),
    ('00000001-0000-0000-0002-000000000004'::uuid, 'completed'),
    ('00000001-0000-0000-0002-000000000005'::uuid, 'canceled')
) AS statuses(id, category)
WHERE options.id = statuses.id
  AND options.property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid
  AND options.status_category IS DISTINCT FROM statuses.category;
