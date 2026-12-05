SET LOCAL lock_timeout = '5s';

-- Separate from adding the constraint so validation takes only a
-- SHARE UPDATE EXCLUSIVE lock and does not block concurrent work log writes.
ALTER TABLE teammate_work_log_entity VALIDATE CONSTRAINT teammate_work_log_entity_entity_type_check;
