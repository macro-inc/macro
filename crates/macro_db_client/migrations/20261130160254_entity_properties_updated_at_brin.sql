-- no-transaction
-- Keep this a single statement: SQLx batches would create an implicit transaction.
-- The search properties backfill reads the entities whose properties changed in
-- a time window. Rows land in the table in near updated_at order, since every
-- write sets updated_at to now, so a block-range index finds a window's rows at
-- almost no size or write cost. No IF NOT EXISTS on purpose: an interrupted
-- build leaves an INVALID index, and the retry must fail until it is dropped by
-- hand (DROP INDEX CONCURRENTLY idx_entity_properties_updated_at_brin).
CREATE INDEX CONCURRENTLY idx_entity_properties_updated_at_brin
    ON entity_properties USING brin (updated_at) WITH (autosummarize = on);
