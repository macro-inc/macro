-- no-transaction
-- The ordered (event_id, id) index also serves event-only source lookups.
DROP INDEX CONCURRENTLY IF EXISTS calendar_event_sources_event_idx;
