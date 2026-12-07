-- Reserve the catalog discriminator before scoped rows can be created.
-- Readers deployed from this foundation must remain safe after later catalog migrations.
SET LOCAL lock_timeout = '5s';
ALTER TABLE property_options ADD COLUMN task_status_scope TEXT;
