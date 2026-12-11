-- A deleted CRM record's discussion waits in the CRM Trash under a parked
-- parent type, which no generated parent column maps to, so deleting the
-- record cascades nothing. Restore puts the type back. Once the Trash copy is
-- gone for any reason (purge, a mailbox restore's leftovers, the team's
-- deletion), the parked discussion is deleted with its mentions.
SET LOCAL lock_timeout = '5s';

ALTER TABLE comms_messages
    DROP CONSTRAINT comms_messages_parent_type_check,
    ADD CONSTRAINT comms_messages_parent_type_check
        CHECK (parent_entity_type IN (
            'channel', 'document', 'initiative', 'crm_company', 'crm_contact', 'call',
            'crm_company_removed', 'crm_contact_removed'
        )) NOT VALID;

DROP TRIGGER trg_cleanup_parent_message_mentions ON comms_messages;
CREATE TRIGGER trg_cleanup_parent_message_mentions
AFTER DELETE ON comms_messages
FOR EACH ROW WHEN (OLD.parent_entity_type IN (
    'crm_company', 'crm_contact', 'crm_company_removed', 'crm_contact_removed'
))
EXECUTE FUNCTION cleanup_parent_message_mentions();

-- Once per statement, since a purge removes thousands of copies. The ids go
-- in as an array so each delete stays on the parent index however many there
-- are.
CREATE FUNCTION purge_parked_crm_discussions() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM comms_messages
    WHERE parent_entity_type = 'crm_company_removed'
      AND parent_entity_id = ANY (ARRAY(
          SELECT record_id::text FROM removed WHERE record_type = 'company'));
    DELETE FROM comms_messages
    WHERE parent_entity_type = 'crm_contact_removed'
      AND parent_entity_id = ANY (ARRAY(
          SELECT record_id::text FROM removed WHERE record_type = 'contact'));
    RETURN NULL;
END;
$$;

CREATE TRIGGER trg_purge_parked_crm_discussions
    AFTER DELETE ON crm_removed_records
    REFERENCING OLD TABLE AS removed
    FOR EACH STATEMENT EXECUTE FUNCTION purge_parked_crm_discussions();
