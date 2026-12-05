-- Companies and people removed because only one mailbox added them. The rows
-- are deleted from the CRM; a copy stays here for 30 days so they can be
-- restored, then the deleted-item poller purges it.

-- The foreign key to team takes a lock on it, held to the end of this file.
SET LOCAL lock_timeout = '5s';

CREATE TABLE crm_record_removals (
    id UUID PRIMARY KEY,
    team_id UUID NOT NULL REFERENCES team(id) ON DELETE CASCADE,
    -- No foreign key: the mailbox may be disconnected while its records are
    -- in the Trash, and the Trash still names it.
    link_id UUID NOT NULL,
    mailbox TEXT NOT NULL,
    mailbox_user_id TEXT NOT NULL,
    removed_by TEXT NOT NULL,
    -- A retry with the same key returns the first removal.
    request_key UUID NOT NULL,
    removed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    purge_after TIMESTAMPTZ NOT NULL,
    company_count INTEGER NOT NULL CHECK (company_count >= 0),
    contact_count INTEGER NOT NULL CHECK (contact_count >= 0),
    UNIQUE (team_id, request_key)
);

CREATE INDEX crm_record_removals_team_removed_at_idx
    ON crm_record_removals (team_id, removed_at DESC, id DESC);
CREATE INDEX crm_record_removals_purge_after_idx
    ON crm_record_removals (purge_after);

-- One removed company (its row and domains) or person (their row, addresses
-- and mailbox sources), as it was when removed.
CREATE TABLE crm_removed_records (
    removal_id UUID NOT NULL REFERENCES crm_record_removals(id) ON DELETE CASCADE,
    record_type TEXT NOT NULL CHECK (record_type IN ('company', 'contact')),
    record_id UUID NOT NULL,
    -- A person's company, when that company was removed with them.
    company_id UUID,
    snapshot JSONB NOT NULL,
    PRIMARY KEY (removal_id, record_type, record_id)
);

-- An admin's removal stops the mailbox's sharing first and records it in the
-- member's sharing history. Validated by the next migration, outside this
-- statement's lock.

ALTER TABLE crm_email_policy_audit
    DROP CONSTRAINT crm_email_policy_audit_action_check,
    ADD CONSTRAINT crm_email_policy_audit_action_check CHECK (action IN (
        'rules_activated', 'all_mail_enabled', 'withdrawn', 'mailbox_revoked',
        'live_targets_changed', 'records_merged', 'stopped_by_admin'
    )) NOT VALID;
