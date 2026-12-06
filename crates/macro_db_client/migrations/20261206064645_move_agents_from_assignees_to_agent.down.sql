-- Put the moved agents back in Assignees, and take away the Agent values the
-- move wrote, unless someone has changed them since. Undoing the Agent
-- property's own migration removes every Agent value anyway.
SET LOCAL lock_timeout = '10s';

UPDATE entity_properties AS assignees
SET values = log.previous_assignees,
    updated_at = now()
FROM agent_field_migration_log AS log
WHERE assignees.property_definition_id = '00000001-0000-0000-0000-000000000001'
  AND assignees.entity_id = log.entity_id
  AND assignees.entity_type = log.entity_type;

DELETE FROM entity_properties AS agent
USING agent_field_migration_log AS log
WHERE agent.property_definition_id = '00000001-0000-0000-0000-000000000017'
  AND agent.entity_id = log.entity_id
  AND agent.entity_type = log.entity_type
  AND log.wrote_agent
  AND agent.values = jsonb_build_object(
      'type', 'EntityReference',
      'value', jsonb_build_array(
          jsonb_build_object('entity_id', log.kept_agent_id, 'entity_type', 'USER')
      )
  );

DROP TABLE agent_field_migration_log;
