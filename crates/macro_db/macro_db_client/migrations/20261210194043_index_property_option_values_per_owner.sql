-- no-transaction

-- Each owner keeps its own copy of a label (each Status catalog has its own
-- options), so values are unique per definition and owner. Options with no
-- owner keep today's per-definition rule. The next two migrations drop the
-- unscoped index and give this one its name, so deployed code that matches
-- the constraint name keeps recognizing duplicate values. If a build is
-- interrupted, drop the leftover INVALID index before running this again.
CREATE UNIQUE INDEX CONCURRENTLY unique_property_options_owner_string_value_sha256
ON property_options (
    property_definition_id,
    COALESCE(owner_user_id, ''),
    COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid),
    digest(string_value, 'sha256')
)
WHERE string_value IS NOT NULL;
