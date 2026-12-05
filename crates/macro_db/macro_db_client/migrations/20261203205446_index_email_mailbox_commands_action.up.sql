-- no-transaction
-- A grouped receipt reads only its own chunks, including terminal ones.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_commands_action`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_commands_action
    ON email_mailbox_commands (link_id, action_id)
    WHERE action_id IS NOT NULL;
