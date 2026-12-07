SET LOCAL lock_timeout = '5s';

DROP TRIGGER database_sync_table_deleted ON database_tables;
DROP FUNCTION database_sync_table_deleted();
DROP FUNCTION database_sync_claim_fenced_write(UUID);
DROP TABLE database_sync_claims;
