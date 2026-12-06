-- no-transaction
-- If a prior build leaves this index INVALID, drop that index concurrently and
-- rerun this migration. Do not skip a leftover index and mark this file applied.
CREATE INDEX CONCURRENTLY idx_document_sub_type_task_catalog_backfill
    ON document_sub_type (document_id) WHERE sub_type = 'task';
