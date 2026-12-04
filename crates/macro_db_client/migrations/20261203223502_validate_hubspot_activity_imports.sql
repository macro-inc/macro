-- Validate the kind check the previous migration re-added NOT VALID, in its
-- own transaction so the scan does not hold that migration's lock.
SET LOCAL lock_timeout = '5s';
ALTER TABLE import_entity VALIDATE CONSTRAINT import_entity_kind_check;
