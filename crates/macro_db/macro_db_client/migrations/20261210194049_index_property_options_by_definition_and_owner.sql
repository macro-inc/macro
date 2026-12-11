-- no-transaction

-- Option reads for a caller keep only unowned options and the caller's own
-- (the system catalog and the caller's Status catalogs). Indexing the owner
-- after the definition lets that read seek to them instead of visiting every
-- owner's copies. The next migration drops the definition-only index this one
-- covers. If a build is interrupted, drop the leftover INVALID index before
-- running this again.
CREATE INDEX CONCURRENTLY idx_property_options_definition_owner
ON property_options (
    property_definition_id,
    COALESCE(owner_user_id, ''),
    COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
);
