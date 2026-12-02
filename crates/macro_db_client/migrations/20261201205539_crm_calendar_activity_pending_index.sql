-- no-transaction
-- Build while existing topic consumers keep writing pending jobs.
CREATE INDEX CONCURRENTLY crm_calendar_activity_pending_ready_idx
    ON crm_calendar_activity_pending (ready_at, event_id);
