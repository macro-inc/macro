-- Retain the identity after a user deletes the field so a read never recreates it.
-- Legacy pipelines acquire it atomically with their column on first read.
SET LOCAL lock_timeout = '5s';
ALTER TABLE crm_pipeline_entities ADD COLUMN last_activity_column_id UUID;
