SET LOCAL lock_timeout = '2s';
SET LOCAL statement_timeout = '5s';

-- Rename the definition once; retain its stable UUID and serialized key.
UPDATE property_definitions SET display_name = 'Blocked by'
WHERE id = '00000001-0000-0000-0000-000000000007'
  AND display_name = 'Depends On';
