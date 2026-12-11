-- Options gain three optional fields any property can use: a group (each
-- property defines its values), an owner (a user or a team; neither means the
-- option belongs to its definition), and the option an owned copy was made
-- from. Status uses them for its catalogs: the group is the category, both
-- owners NULL is the system catalog, and a catalog's copy of a built-in points
-- at it through source_option_id. Owners carry no foreign keys, like
-- task_catalog_bindings.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

ALTER TABLE property_options
    ADD COLUMN option_group TEXT,
    ADD COLUMN owner_user_id TEXT,
    ADD COLUMN owner_team_id UUID,
    ADD COLUMN source_option_id UUID;

-- Existing labels, ids and display orders stay as they are.
UPDATE property_options AS options
SET option_group = statuses.option_group
FROM (VALUES
    ('00000001-0000-0000-0002-000000000001'::uuid, 'unstarted'),
    ('00000001-0000-0000-0002-000000000002'::uuid, 'started'),
    ('00000001-0000-0000-0002-000000000003'::uuid, 'started'),
    ('00000001-0000-0000-0002-000000000004'::uuid, 'completed'),
    ('00000001-0000-0000-0002-000000000005'::uuid, 'canceled')
) AS statuses (id, option_group)
WHERE options.id = statuses.id
    AND options.property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid;

-- Backlog sorts before Not Started (0) and Duplicate after Canceled (4).
INSERT INTO property_options (
    id, property_definition_id, display_order, string_value, option_group
) VALUES
    ('00000001-0000-0000-0002-000000000006'::uuid,
        '00000001-0000-0000-0000-000000000002'::uuid, -1, 'Backlog', 'backlog'),
    ('00000001-0000-0000-0002-000000000007'::uuid,
        '00000001-0000-0000-0000-000000000002'::uuid, 5, 'Duplicate', 'canceled')
ON CONFLICT (id) DO NOTHING;

-- An owner is a user or a team, never both, and only an owned option has a
-- source. Every Status option is in one of Status's five groups; Status code
-- validates the same set. Validated separately; the source's foreign key
-- follows its index.
ALTER TABLE property_options
    ADD CONSTRAINT property_options_owner_group_source CHECK (
        (owner_user_id IS NULL OR owner_team_id IS NULL)
        AND (source_option_id IS NULL
            OR owner_user_id IS NOT NULL
            OR owner_team_id IS NOT NULL)
        AND (property_definition_id <> '00000001-0000-0000-0000-000000000002'::uuid
            OR (option_group IS NOT NULL
                AND option_group IN ('backlog', 'unstarted', 'started', 'completed', 'canceled')))
    ) NOT VALID;
