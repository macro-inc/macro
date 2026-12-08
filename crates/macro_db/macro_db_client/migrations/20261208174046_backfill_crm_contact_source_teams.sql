-- no-transaction
-- The procedure commits 1,000-row keyset pages. Keep CALL as the only statement
-- so SQLx does not wrap it in an implicit transaction. Retrying is idempotent.
CALL crm_backfill_contact_source_teams();
