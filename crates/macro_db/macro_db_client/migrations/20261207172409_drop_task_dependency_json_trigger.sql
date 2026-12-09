-- Merge only after #11844 is fully deployed and no legacy service instances remain.
-- Deploy the bulk-option dependency rejection before applying this migration.
SET LOCAL lock_timeout = '1s';
SET LOCAL statement_timeout = '5s';

DROP TRIGGER task_dependency_json_changed ON entity_properties;
DROP FUNCTION sync_legacy_task_dependency_write();
