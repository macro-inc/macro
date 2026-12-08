-- no-transaction
-- Projections of one thread or message apply in insertion order.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_projection_outbox_entity_fifo`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_projection_outbox_entity_fifo
    ON email_projection_outbox (
        link_id,
        (COALESCE(payload->>'thread_id', payload->>'message_id', payload->>'kind')),
        seq NULLS FIRST,
        id
    );
