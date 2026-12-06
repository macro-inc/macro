-- no-transaction
-- Shared unpark sweep and per-link recovery read one mailbox's parked commands.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_commands_parked_link`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_commands_parked_link
    ON email_mailbox_commands (link_id, generation, id)
    WHERE parked_at IS NOT NULL;
