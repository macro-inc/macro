-- A Trash entry is either what one mailbox alone added or records a member
-- deleted. A deletion names no mailbox. Older services insert only mailbox
-- removals, which the default keeps valid; the check is validated separately.
-- A deletion keeps what it answered, so its request key returns that answer
-- even once everything is restored; a fully restored deletion stays, out of
-- the Trash, until it would have been purged.
SET LOCAL lock_timeout = '5s';
ALTER TABLE crm_record_removals
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'mailbox',
    ADD COLUMN restored_at TIMESTAMPTZ,
    ADD COLUMN deleted_companies UUID[],
    ADD COLUMN deleted_contacts UUID[],
    ADD COLUMN blocked_domains TEXT[],
    ALTER COLUMN link_id DROP NOT NULL,
    ALTER COLUMN mailbox DROP NOT NULL,
    ALTER COLUMN mailbox_user_id DROP NOT NULL,
    ADD CONSTRAINT crm_record_removals_kind_check CHECK (
        (kind = 'mailbox' AND link_id IS NOT NULL AND mailbox IS NOT NULL AND mailbox_user_id IS NOT NULL
         AND restored_at IS NULL AND deleted_companies IS NULL AND deleted_contacts IS NULL
         AND blocked_domains IS NULL)
        OR (kind = 'deletion' AND link_id IS NULL AND mailbox IS NULL AND mailbox_user_id IS NULL
            AND deleted_companies IS NOT NULL AND deleted_contacts IS NOT NULL
            AND blocked_domains IS NOT NULL)
    ) NOT VALID;
-- The deletion that blocked a domain, so restoring it lifts that block.
-- Purging the deletion clears it and the block stays as an ordinary one.
ALTER TABLE crm_blocked_domains ADD COLUMN removal_id UUID;
