SET LOCAL lock_timeout = '5s';

DROP TABLE email_imap_host_catchup_deferred;
DROP TABLE email_imap_host_catchup;
DROP TABLE email_mailbox_work_quarantine;

DROP TRIGGER email_mailbox_command_targets_follow_parent ON email_mailbox_commands;
DROP TRIGGER email_mailbox_command_targets_derive_facts ON email_mailbox_command_targets;
DROP FUNCTION email_follow_mailbox_command_target_parent();
DROP FUNCTION email_derive_mailbox_command_target();
ALTER TABLE email_mailbox_command_targets
    DROP COLUMN parent_link_id,
    DROP COLUMN parent_generation,
    DROP COLUMN parent_accepted_order,
    DROP COLUMN parent_unfinished;

DROP TRIGGER email_mailbox_commands_rearm ON email_mailbox_commands;
DROP FUNCTION email_rearm_mailbox_command();
DROP TRIGGER email_mailbox_commands_derive_provider ON email_mailbox_commands;
ALTER TABLE email_mailbox_commands
    DROP COLUMN provider,
    DROP COLUMN parked_at,
    DROP COLUMN blocked_until,
    DROP COLUMN action_id;

DROP TRIGGER email_scheduled_messages_rearm_draft ON email_scheduled_messages;
DROP FUNCTION email_rearm_scheduled_mailbox_draft();
DROP TRIGGER email_mailbox_drafts_rearm ON email_mailbox_drafts;
DROP FUNCTION email_rearm_mailbox_draft();
DROP TRIGGER email_mailbox_drafts_derive_provider ON email_mailbox_drafts;
ALTER TABLE email_mailbox_drafts
    DROP COLUMN provider,
    DROP COLUMN parked_at,
    DROP COLUMN blocked_until;

DROP TABLE email_projection_unpark_sweep;
ALTER TABLE email_projection_outbox
    DROP COLUMN seq,
    DROP COLUMN parked_at,
    DROP COLUMN blocked_until;

DROP TRIGGER email_message_reconciliation_derive_provider ON email_message_reconciliation;
ALTER TABLE email_message_reconciliation
    DROP COLUMN provider,
    DROP COLUMN parked_at;

DROP TRIGGER email_sync_streams_derive_provider ON email_sync_streams;
ALTER TABLE email_sync_streams
    DROP COLUMN provider,
    DROP COLUMN notification_revision,
    DROP COLUMN leased_notification_revision,
    DROP COLUMN provider_retry_at,
    DROP COLUMN parked_at;
DROP FUNCTION email_set_mailbox_work_provider();

DELETE FROM contact_inbox_members WHERE list_key = 'imap';
ALTER TABLE contact_inbox_members
    DROP CONSTRAINT contact_inbox_members_list_key_check,
    ADD CONSTRAINT contact_inbox_members_list_key_check
        CHECK (list_key IN ('gmail', 'outlook'));

ALTER TABLE email_mailbox_folders DROP COLUMN sync_enabled;

DROP TABLE email_imap_link_state;

DROP TABLE email_imap_connection_attempts;
