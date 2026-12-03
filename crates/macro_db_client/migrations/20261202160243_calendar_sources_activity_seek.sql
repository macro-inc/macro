-- no-transaction
CREATE INDEX CONCURRENTLY calendar_event_sources_activity_event_id_idx
    ON calendar_event_sources (event_id, id);
