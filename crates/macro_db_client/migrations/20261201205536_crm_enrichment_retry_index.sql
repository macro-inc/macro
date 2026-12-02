-- no-transaction
CREATE INDEX CONCURRENTLY crm_enrichment_activity_outbox_ready_idx
    ON crm_enrichment_activity_outbox (ready_at, id);
