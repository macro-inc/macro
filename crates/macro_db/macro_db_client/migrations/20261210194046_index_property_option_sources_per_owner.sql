-- no-transaction

-- An owner holds at most one copy of each source option (a Status catalog at
-- most one copy of each built-in). Leading with the source also serves the
-- source foreign key's checks when an option is deleted, and lookups of every
-- copy of an option. Only copies carry a source. If a build is interrupted,
-- drop the leftover INVALID index before running this again.
CREATE UNIQUE INDEX CONCURRENTLY unique_property_options_source_per_owner
ON property_options (
    source_option_id,
    COALESCE(owner_user_id, ''),
    COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
)
WHERE source_option_id IS NOT NULL;
