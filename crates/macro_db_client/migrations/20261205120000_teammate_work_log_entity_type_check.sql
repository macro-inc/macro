SET LOCAL lock_timeout = '2s';

-- A work log link's entity_type is one of model_entity::EntityType's stored
-- spellings. Validated by the next migration so writes are not blocked.
ALTER TABLE teammate_work_log_entity
    ADD CONSTRAINT teammate_work_log_entity_entity_type_check CHECK (entity_type IN (
        'user', 'chat', 'channel', 'channel_message', 'document', 'project',
        'email_thread', 'calendar_event', 'team', 'call', 'foreign_entity',
        'static_file', 'crm_company', 'crm_contact', 'crm_pipeline', 'reminder',
        'harness', 'skill', 'agent_session', 'scheduled_action', 'initiative',
        'database', 'database_row', 'form', 'external_chat'
    )) NOT VALID;
