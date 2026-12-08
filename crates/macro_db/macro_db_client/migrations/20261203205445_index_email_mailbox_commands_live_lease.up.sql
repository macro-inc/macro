-- no-transaction
-- Draft exclusion probes only commands that hold a live lease.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_commands_live_lease`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_commands_live_lease
    ON email_mailbox_commands (link_id, generation, lease_until, id)
    WHERE lease_id IS NOT NULL AND status IN ('pending', 'running', 'confirming');
