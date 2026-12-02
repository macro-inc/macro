SET LOCAL lock_timeout = '5s';

DROP FUNCTION database_sync_claim_fenced_write(UUID);
DROP TABLE database_sync_claims;
