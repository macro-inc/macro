SET LOCAL lock_timeout = '5s';
ALTER TABLE import_entity VALIDATE CONSTRAINT import_entity_source_check;
ALTER TABLE import_entity VALIDATE CONSTRAINT import_entity_kind_check;
ALTER TABLE import_run VALIDATE CONSTRAINT import_run_source_check;
ALTER TABLE import_run VALIDATE CONSTRAINT import_run_error_kind_check;
