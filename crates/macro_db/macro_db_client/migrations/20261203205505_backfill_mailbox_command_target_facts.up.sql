-- no-transaction
-- Fill the command-target facts that 20261203205442_imap_mailbox_schema added,
-- for commands still in flight; terminal history keeps NULL facts. Runs outside
-- that file's DDL transaction, in short batches that each commit, so old
-- mailbox workers wait on at most one batch of target rows. The file's only
-- statement is this DO block, which may COMMIT because it runs outside a
-- transaction block. Rerunning it fills only rows still missing their facts.
--
-- The triggers from that migration keep every new or changed target current.
-- A target whose command finishes concurrently is filled by its trigger, or
-- skipped here once the trigger has filled it.
DO $$
DECLARE
    after_id uuid := '00000000-0000-0000-0000-000000000000';
    batch uuid[];
BEGIN
    LOOP
        PERFORM set_config('lock_timeout', '5s', true);
        SELECT array_agg(id ORDER BY id)
        INTO batch
        FROM (
            SELECT id
            FROM email_mailbox_commands
            WHERE id > after_id
                AND status IN ('pending', 'running', 'confirming')
            ORDER BY id
            LIMIT 200
        ) commands;
        EXIT WHEN batch IS NULL;
        UPDATE email_mailbox_command_targets target
        SET (parent_link_id, parent_generation, parent_accepted_order, parent_unfinished) = (
            command.link_id,
            command.generation,
            command.accepted_order,
            command.status IN ('pending', 'running', 'confirming')
        )
        FROM email_mailbox_commands command
        WHERE command.id = target.command_id
            AND target.command_id = ANY(batch)
            AND target.parent_link_id IS NULL;
        after_id := batch[array_length(batch, 1)];
        COMMIT;
    END LOOP;
END
$$;
