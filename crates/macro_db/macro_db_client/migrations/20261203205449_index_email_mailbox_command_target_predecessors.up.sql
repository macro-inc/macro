-- no-transaction
-- Finds unfinished earlier commands that target the same message.
-- Built CONCURRENTLY, as the file's only statement, so writers keep running.
-- An interrupted build leaves an INVALID index that IF NOT EXISTS skips; drop
-- it (`DROP INDEX CONCURRENTLY email_mailbox_command_target_predecessors`) before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS email_mailbox_command_target_predecessors
    ON email_mailbox_command_targets
    (message_id, parent_link_id, parent_generation, parent_accepted_order, command_id)
    WHERE parent_unfinished;
