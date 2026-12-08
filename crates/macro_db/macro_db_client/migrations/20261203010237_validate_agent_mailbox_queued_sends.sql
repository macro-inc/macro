-- Validation scans agent_mailbox_messages under SHARE UPDATE EXCLUSIVE,
-- which does not block its readers or writers.
SET LOCAL lock_timeout = '5s';

ALTER TABLE agent_mailbox_messages VALIDATE CONSTRAINT agent_mailbox_messages_send_state_check;
ALTER TABLE agent_mailbox_messages VALIDATE CONSTRAINT agent_mailbox_messages_send_state_outbound_check;
ALTER TABLE agent_mailbox_messages VALIDATE CONSTRAINT agent_mailbox_messages_queued_check;
