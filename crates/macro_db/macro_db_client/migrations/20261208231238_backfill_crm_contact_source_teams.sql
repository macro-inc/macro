-- no-transaction
-- Each 1,000-row page commits separately so row locks do not span the table.
-- Safe to rerun after interruption: earlier pages stay committed.
CALL crm_backfill_contact_source_teams();
