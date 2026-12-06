-- no-transaction
-- Reconnect rebinding and command ordering read one mailbox generation.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_commands_active_link_order`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_commands_active_link_order
    ON email_mailbox_commands (link_id, generation, accepted_order)
    INCLUDE (id)
    WHERE status IN ('pending', 'running', 'confirming');
