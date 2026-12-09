-- Tables the IMAP engine owns. Each belongs to one IMAP email link, and
-- disconnecting the link cascades its retained mail and secrets. All are new,
-- so only the foreign keys to email_links take a lock on an existing table.
SET LOCAL lock_timeout = '5s';

CREATE TABLE imap_accounts (
    link_id UUID PRIMARY KEY REFERENCES email_links(id) ON DELETE CASCADE,
    user_id TEXT NOT NULL,
    sync_generation BIGINT NOT NULL,
    grant_generation BIGINT NOT NULL,
    credential_ciphertext BYTEA NOT NULL,
    state JSONB NOT NULL DEFAULT '{}'::jsonb,
    revision BIGINT NOT NULL DEFAULT 0,
    folder_preferences_revision BIGINT NOT NULL DEFAULT 0,
    folder_role_overrides JSONB NOT NULL DEFAULT '{}'::jsonb,
    excluded_folder_ids JSONB NOT NULL DEFAULT '[]'::jsonb,
    lease_id UUID,
    lease_until TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX imap_accounts_scheduler ON imap_accounts (updated_at, link_id);

-- Connection ownership is separate from short command leases. Owners close
-- sockets within 240 seconds; takeover waits 360, leaving a fenced handover gap.
CREATE TABLE imap_account_owners (
    link_id UUID PRIMARY KEY REFERENCES imap_accounts(link_id) ON DELETE CASCADE,
    owner_id UUID NOT NULL,
    sync_generation BIGINT NOT NULL,
    grant_generation BIGINT NOT NULL,
    lease_until TIMESTAMPTZ NOT NULL
);

CREATE TABLE imap_state_entries (
    link_id UUID NOT NULL REFERENCES imap_accounts(link_id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    key TEXT NOT NULL,
    folder_id TEXT,
    message_id TEXT,
    sequence BIGINT,
    received_at TIMESTAMPTZ,
    document JSONB NOT NULL,
    body BYTEA,
    PRIMARY KEY (link_id, kind, key)
);
-- Draft hydration and cleanup find children by message id.
CREATE INDEX imap_state_message_children ON imap_state_entries (link_id, kind, message_id)
    WHERE kind IN ('attachment', 'upload');
CREATE INDEX imap_state_folder_changes ON imap_state_entries (link_id, folder_id, sequence)
    WHERE kind = 'change';
CREATE INDEX imap_state_recent_messages ON imap_state_entries (link_id, received_at DESC, key)
    WHERE kind = 'message';

-- Sent-copy reconciliation finds a draft by its Message-ID, without loading drafts.
CREATE INDEX imap_state_draft_message_ids
    ON imap_state_entries (link_id, (btrim(document #>> '{input,content,message_id}', '<>')))
    WHERE kind = 'draft';
CREATE INDEX imap_state_frozen_message_ids
    ON imap_state_entries (link_id, (btrim(document ->> 'message_id', '<>')))
    WHERE kind = 'frozen_submission';

-- Synchronization state of one folder incarnation: counters checkpointed at SELECT
-- time, the position of a plan cut short by its budget (with the SELECT counters it
-- started from and its kind), repair schedules and cursors, and rotation times. A
-- Gmail label feed has a row for its projection backfill only.
CREATE TABLE imap_folder_state (
    link_id UUID NOT NULL REFERENCES imap_accounts(link_id) ON DELETE CASCADE,
    folder_id TEXT NOT NULL,
    uid_validity BIGINT NOT NULL CHECK (uid_validity BETWEEN 0 AND 4294967295),
    uid_next BIGINT CHECK (uid_next BETWEEN 1 AND 4294967295),
    messages BIGINT CHECK (messages BETWEEN 0 AND 4294967295),
    -- RFC 7162 mod-sequences are 63-bit.
    highest_modseq BIGINT CHECK (highest_modseq >= 0),
    last_full_sync_at TIMESTAMPTZ,
    full_sync_due_at TIMESTAMPTZ,
    scan_after BIGINT CHECK (scan_after BETWEEN 0 AND 4294967295),
    scan_uid_next BIGINT CHECK (scan_uid_next BETWEEN 1 AND 4294967295),
    scan_messages BIGINT CHECK (scan_messages BETWEEN 0 AND 4294967295),
    scan_highest_modseq BIGINT CHECK (scan_highest_modseq >= 0),
    scan_kind TEXT CHECK (scan_kind IN ('full', 'new_only', 'changed_since')),
    scan_changed_since BIGINT CHECK (scan_changed_since >= 0),
    -- The narrowed end of the next window after an overflow or a deadline cut.
    scan_window_end BIGINT CHECK (scan_window_end BETWEEN 1 AND 4294967295),
    rescan_required BOOLEAN NOT NULL DEFAULT false,
    repair_due_at TIMESTAMPTZ,
    unreadable_due_at TIMESTAMPTZ,
    -- Last UID a repair round reached; repairs continue above it across rounds.
    repair_after BIGINT CHECK (repair_after BETWEEN 0 AND 4294967295),
    backfill_after BIGINT CHECK (backfill_after BETWEEN 0 AND 4294967295),
    -- A rebuilt feed backfills only once its old rows are retired.
    rebuilding BOOLEAN NOT NULL DEFAULT false,
    last_pass_at TIMESTAMPTZ,
    -- The last STATUS of the folder, successful or not, so STATUS rotates.
    status_checked_at TIMESTAMPTZ,
    CHECK ((scan_after IS NULL) = (scan_messages IS NULL)),
    CHECK ((scan_after IS NULL) = (scan_kind IS NULL)),
    CHECK ((scan_kind IS NOT DISTINCT FROM 'changed_since') = (scan_changed_since IS NOT NULL)),
    PRIMARY KEY (link_id, folder_id)
);

-- One message's place in a folder incarnation. A vanished location stays
-- matchable for moves until expiry. A location without a message is either
-- pending its header FETCH or unreadable; both are retried.
CREATE TABLE imap_message_locations (
    link_id UUID NOT NULL REFERENCES imap_accounts(link_id) ON DELETE CASCADE,
    folder_id TEXT NOT NULL,
    uid_validity BIGINT NOT NULL CHECK (uid_validity BETWEEN 0 AND 4294967295),
    uid BIGINT NOT NULL CHECK (uid BETWEEN 1 AND 4294967295),
    message_id TEXT,
    fingerprint BYTEA CHECK (octet_length(fingerprint) = 32),
    flags TEXT[] NOT NULL DEFAULT '{}',
    modseq BIGINT CHECK (modseq >= 0),
    gmail_labels TEXT[],
    fresh_since TIMESTAMPTZ,
    vanished_at TIMESTAMPTZ,
    -- A reply without FLAGS: the stored flags are stale until refetched.
    needs_refresh BOOLEAN NOT NULL DEFAULT false,
    unreadable_reason TEXT,
    CHECK ((message_id IS NOT NULL AND fingerprint IS NOT NULL AND unreadable_reason IS NULL)
        OR (message_id IS NULL AND fingerprint IS NULL AND unreadable_reason IS NOT NULL
            AND vanished_at IS NULL)),
    PRIMARY KEY (link_id, folder_id, uid_validity, uid)
);
-- Range reads of a folder's live locations.
CREATE INDEX imap_message_locations_live ON imap_message_locations (link_id, folder_id, uid_validity, uid)
    WHERE vanished_at IS NULL;
-- Changes pages walk one folder's live messages in id order.
CREATE INDEX imap_message_locations_folder_messages ON imap_message_locations (link_id, folder_id, message_id)
    WHERE vanished_at IS NULL AND message_id IS NOT NULL;
CREATE INDEX imap_message_locations_message ON imap_message_locations (link_id, message_id)
    WHERE message_id IS NOT NULL;
CREATE INDEX imap_message_locations_fingerprint ON imap_message_locations (link_id, fingerprint)
    WHERE fingerprint IS NOT NULL;
CREATE INDEX imap_message_locations_vanished ON imap_message_locations (link_id, vanished_at)
    WHERE vanished_at IS NOT NULL;
-- Rows a repair pass refetches, per folder.
CREATE INDEX imap_message_locations_repair ON imap_message_locations (link_id, folder_id, uid_validity, uid)
    WHERE vanished_at IS NULL AND (unreadable_reason IS NOT NULL OR needs_refresh);

-- Macro's MOVE without COPYUID: the destination UID is unknown until a scan
-- finds the message there by fingerprint. Reservations expire.
CREATE TABLE imap_move_reservations (
    link_id UUID NOT NULL REFERENCES imap_accounts(link_id) ON DELETE CASCADE,
    folder_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    fingerprint BYTEA NOT NULL CHECK (octet_length(fingerprint) = 32),
    reserved_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (link_id, folder_id, message_id)
);
CREATE INDEX imap_move_reservations_fingerprint ON imap_move_reservations (link_id, fingerprint);
CREATE INDEX imap_move_reservations_expiry ON imap_move_reservations (link_id, reserved_at);
-- Destination-scoped candidates, newest first.
CREATE INDEX imap_move_reservations_destination
    ON imap_move_reservations (link_id, folder_id, fingerprint, reserved_at DESC, message_id DESC);
-- Orphan checks look reservations up by message.
CREATE INDEX imap_move_reservations_message ON imap_move_reservations (link_id, message_id);

-- A replaced epoch, removed folder or rebuilt label feed, queued in the
-- transaction that replaces it. Readers ignore its rows at once; maintenance
-- retires them in UID order from `after_uid`, so each batch starts where the last
-- one stopped. A rebuild's rows are deleted outright: they are projections, not
-- identity evidence.
CREATE TABLE imap_location_retirements (
    link_id UUID NOT NULL REFERENCES imap_accounts(link_id) ON DELETE CASCADE,
    folder_id TEXT NOT NULL,
    uid_validity BIGINT NOT NULL CHECK (uid_validity BETWEEN 0 AND 4294967295),
    after_uid BIGINT NOT NULL DEFAULT 0 CHECK (after_uid BETWEEN 0 AND 4294967295),
    rebuild BOOLEAN NOT NULL DEFAULT false,
    PRIMARY KEY (link_id, folder_id, uid_validity)
);

-- Shared protocol timing only; the key is a digest so hostnames are not retained.
CREATE TABLE imap_idle_hosts (
    host_hash TEXT PRIMARY KEY,
    state JSONB NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX imap_idle_hosts_expiry ON imap_idle_hosts (updated_at);

CREATE TABLE imap_verifications (
    id UUID PRIMARY KEY,
    user_id TEXT NOT NULL,
    credential_ciphertext BYTEA NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_by UUID REFERENCES email_links(id) ON DELETE CASCADE
);
CREATE INDEX imap_verifications_expiry ON imap_verifications (expires_at);
-- Consumed receipts are retained; expiry cleanup skips that growing history.
CREATE INDEX imap_verifications_unconsumed_expiry ON imap_verifications (expires_at, id)
    WHERE consumed_by IS NULL;

-- Public-host hashes and keyed owner/login pseudonyms with attempt counts; no raw credentials.
CREATE TABLE imap_verification_limits (
    scope_hash TEXT NOT NULL,
    window_start TIMESTAMPTZ NOT NULL,
    attempts INTEGER NOT NULL CHECK (attempts > 0),
    PRIMARY KEY (scope_hash, window_start)
);
CREATE INDEX imap_verification_limits_expiry ON imap_verification_limits (window_start);

-- Settings can inspect an active link that needs reauthentication. Commands,
-- watches and state writes add the credential-health fence.
CREATE VIEW imap_current_links AS
    SELECT id, macro_id, sync_generation, grant_generation, needs_reauth
    FROM email_links
    WHERE provider = 'IMAP' AND is_sync_active
        AND disconnect_requested_at IS NULL AND deleting_at IS NULL;
