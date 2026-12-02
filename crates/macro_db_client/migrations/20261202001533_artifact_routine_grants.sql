-- artifact_grants is new and small; replacing its checks scans it once.
SET LOCAL lock_timeout = '3s';

-- An artifact owner may also approve a routine that pages ask to run now.
-- Its target is the routine (scheduled action); it reads no database, and
-- `config` holds the gap between runs and the routine revision approved.
ALTER TABLE artifact_grants DROP CONSTRAINT artifact_grants_kind_check;
ALTER TABLE artifact_grants
    ADD CONSTRAINT artifact_grants_kind_check CHECK (kind IN ('shared_read', 'routine'));
ALTER TABLE artifact_grants
    ADD CONSTRAINT artifact_grants_routine_target CHECK (
        kind <> 'routine' OR (target_id IS NOT NULL AND database_id IS NULL)
    );
