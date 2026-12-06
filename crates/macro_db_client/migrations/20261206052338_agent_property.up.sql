-- Agent: the one in-app agent (a `bot|` user) that works on a task or project
-- automatically. Agents leave Assignees for this field; the services keep it
-- to a single eligible agent. Not required, so existing entities have no row
-- for it until someone sets one.
-- The UUID mirrors system_properties::SystemPropertyKey::Agent (0x17).
INSERT INTO property_definitions (
        id,
        team_id,
        user_id,
        display_name,
        data_type,
        is_multi_select,
        specific_entity_type,
        is_system
    )
VALUES (
        '00000001-0000-0000-0000-000000000017',
        NULL,
        NULL,
        'Agent',
        'ENTITY',
        false,
        'USER',
        true
    )
ON CONFLICT (id) DO NOTHING;

-- A team or personal property already named Agent now has a reserved name:
-- check_property_name_not_system would refuse its next update. It keeps
-- working, with its values, under a name of its own: "<name> (custom)", or,
-- where its owner already has that name, one ending in its own id. Its values
-- stay where they are: they name whatever their owners chose, not agents the
-- built-in field accepts.
UPDATE property_definitions AS custom
SET display_name = custom.display_name || ' (custom)',
    updated_at = NOW()
WHERE custom.is_system = FALSE
  AND custom.database_id IS NULL
  AND lower(custom.display_name) = 'agent'
  AND NOT EXISTS (
      SELECT 1
      FROM property_definitions AS taken
      WHERE taken.id <> custom.id
        AND taken.database_id IS NULL
        AND lower(taken.display_name) = lower(custom.display_name || ' (custom)')
        AND (
            (custom.user_id IS NOT NULL AND taken.user_id = custom.user_id)
            OR (custom.team_id IS NOT NULL AND taken.team_id = custom.team_id)
        )
  );

UPDATE property_definitions AS custom
SET display_name = custom.display_name || ' (custom ' || custom.id::text || ')',
    updated_at = NOW()
WHERE custom.is_system = FALSE
  AND custom.database_id IS NULL
  AND lower(custom.display_name) = 'agent';
