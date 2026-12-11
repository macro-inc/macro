-- no-transaction
-- A removal's private copies, the only ones the Trash hides from a viewer,
-- found without reading the rest of a large removal.
-- Built CONCURRENTLY as the file's only statement so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid = to_regclass('crm_removed_records_user_id_idx')`
-- and drop an invalid index (`DROP INDEX CONCURRENTLY crm_removed_records_user_id_idx`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS crm_removed_records_user_id_idx
    ON crm_removed_records (removal_id) WHERE user_id IS NOT NULL;
