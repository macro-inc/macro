-- Provider routing and parking on the shared mailbox work queues, plus the
-- IMAP enrollment and catch-up tables. Every change to an existing table is
-- catalog-only (nullable columns or constant defaults), so this file holds its
-- locks briefly; indexes on existing tables are built CONCURRENTLY in the files
-- that follow.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '5s';

-- Enrollment

-- Pending attempts own no mail and hold no plaintext credentials. An attempt
-- stays replayable until its link and initial stream commit together;
-- completed receipts make retries safe.
CREATE TABLE email_imap_connection_attempts (
    id UUID PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES "User"(id) ON DELETE CASCADE,
    credential_owner TEXT NOT NULL,
    email TEXT NOT NULL,
    link_id UUID NOT NULL,
    verification_id UUID NOT NULL,
    expected_generation BIGINT,
    sync_generation BIGINT NOT NULL CHECK (sync_generation > 0),
    grant_generation BIGINT NOT NULL CHECK (grant_generation > 0),
    completed BOOLEAN NOT NULL DEFAULT false,
    lease_id UUID,
    lease_until TIMESTAMPTZ,
    recovery_at TIMESTAMPTZ NOT NULL DEFAULT (now() + interval '2 minutes'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX email_imap_connection_attempts_pending_link
    ON email_imap_connection_attempts (link_id) WHERE NOT completed;
CREATE INDEX email_imap_connection_attempts_due
    ON email_imap_connection_attempts (
        (CASE WHEN completed THEN 'infinity'::timestamptz
            ELSE GREATEST(recovery_at, COALESCE(lease_until, '-infinity'::timestamptz))
        END), id
    ) WHERE (CASE WHEN completed THEN 'infinity'::timestamptz
        ELSE GREATEST(recovery_at, COALESCE(lease_until, '-infinity'::timestamptz))
    END) < 'infinity'::timestamptz;

-- Mailbox links

-- IMAP-only link state: the engine's reported sync health and the newest
-- host notification applied for the link's current generations. A link
-- without a row has no reported issue and has applied no notification.
CREATE TABLE email_imap_link_state (
    link_id UUID PRIMARY KEY REFERENCES email_links(id) ON DELETE CASCADE,
    mailbox_issue TEXT,
    -- Messages the engine could not read; its full scans retry them.
    unreadable_messages INTEGER NOT NULL DEFAULT 0 CHECK (unreadable_messages >= 0),
    notification_revision BIGINT NOT NULL DEFAULT 0,
    notification_sync_generation BIGINT NOT NULL DEFAULT 0,
    notification_grant_generation BIGINT NOT NULL DEFAULT 0
);

-- Excluded folders stay in the role catalog with their sync paused.
ALTER TABLE email_mailbox_folders
    ADD COLUMN sync_enabled BOOLEAN NOT NULL DEFAULT true;

-- Contacts accept the IMAP inbox list. NOT VALID here; the next file validates.
ALTER TABLE contact_inbox_members
    DROP CONSTRAINT contact_inbox_members_list_key_check,
    ADD CONSTRAINT contact_inbox_members_list_key_check
        CHECK (list_key IN ('gmail', 'outlook', 'imap')) NOT VALID;

-- Provider routing and parking on shared mailbox work
--
-- Each work row carries its link's provider so every provider's worker claims
-- only its own rows, and parked_at/blocked_until let a worker set aside a
-- mailbox it cannot serve. Deployed writers don't set these columns: the
-- provider triggers fill them, and the re-arm triggers clear parking whenever
-- a business field changes. Existing sync streams and reconciliation rows get
-- the constant 'OUTLOOK' default (no rewrite); existing drafts and commands
-- keep a NULL provider, drained by the NULL-provider claim indexes.

CREATE FUNCTION email_set_mailbox_work_provider() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    -- A link's provider never changes, so a copy on the work row stays correct.
    SELECT l.provider INTO NEW.provider
    FROM public.email_links l
    WHERE l.id = NEW.link_id;

    IF NOT FOUND THEN
        RAISE foreign_key_violation USING MESSAGE = 'mailbox link is missing';
    END IF;

    RETURN NEW;
END;
$$;

ALTER TABLE email_sync_streams
    ADD COLUMN provider email_user_provider_enum NOT NULL DEFAULT 'OUTLOOK',
    ADD COLUMN notification_revision BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN leased_notification_revision BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN provider_retry_at TIMESTAMPTZ,
    ADD COLUMN parked_at TIMESTAMPTZ;
COMMENT ON COLUMN email_sync_streams.provider
    IS 'Authoritative link provider; legacy Outlook streams use the metadata-only default.';
CREATE TRIGGER email_sync_streams_derive_provider
    BEFORE INSERT OR UPDATE OF link_id, provider ON email_sync_streams
    FOR EACH ROW EXECUTE FUNCTION email_set_mailbox_work_provider();

ALTER TABLE email_message_reconciliation
    ADD COLUMN provider email_user_provider_enum NOT NULL DEFAULT 'OUTLOOK',
    ADD COLUMN parked_at TIMESTAMPTZ;
COMMENT ON COLUMN email_message_reconciliation.provider
    IS 'Authoritative link provider; legacy cleanup rows are relabelled by claims when due.';
CREATE TRIGGER email_message_reconciliation_derive_provider
    BEFORE INSERT OR UPDATE OF link_id, provider ON email_message_reconciliation
    FOR EACH ROW EXECUTE FUNCTION email_set_mailbox_work_provider();

-- seq orders projections of one entity. A volatile default added with the
-- column would rewrite the table, so it is set afterwards: existing rows keep
-- NULL and sort first.
CREATE SEQUENCE email_projection_outbox_sequence;
ALTER TABLE email_projection_outbox
    ADD COLUMN seq BIGINT,
    ADD COLUMN parked_at TIMESTAMPTZ,
    ADD COLUMN blocked_until TIMESTAMPTZ;
ALTER TABLE email_projection_outbox
    ALTER COLUMN seq SET DEFAULT nextval('email_projection_outbox_sequence');
ALTER SEQUENCE email_projection_outbox_sequence OWNED BY email_projection_outbox.seq;

-- Resumable cursor of the projection unpark sweep. Each page holds this row's
-- lock until its cursor commits, so a crash loses no position.
CREATE TABLE email_projection_unpark_sweep (
    id BOOLEAN PRIMARY KEY DEFAULT true CHECK (id),
    link_after UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    available_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_completed_at TIMESTAMPTZ,
    links_scanned BIGINT NOT NULL DEFAULT 0,
    rows_unparked BIGINT NOT NULL DEFAULT 0
);
INSERT INTO email_projection_unpark_sweep (id) VALUES (true);

ALTER TABLE email_mailbox_drafts
    ADD COLUMN provider email_user_provider_enum,
    ADD COLUMN parked_at TIMESTAMPTZ,
    ADD COLUMN blocked_until TIMESTAMPTZ;
CREATE TRIGGER email_mailbox_drafts_derive_provider
    BEFORE INSERT OR UPDATE OF link_id, provider ON email_mailbox_drafts
    FOR EACH ROW EXECUTE FUNCTION email_set_mailbox_work_provider();

-- A real edit or retry re-arms parked work without changing its deadline or
-- lease, and routes a legacy NULL-provider draft on that same write.
CREATE FUNCTION email_rearm_mailbox_draft() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.link_id IS DISTINCT FROM OLD.link_id
        OR NEW.generation IS DISTINCT FROM OLD.generation
        OR NEW.revision IS DISTINCT FROM OLD.revision
        OR NEW.desired_content IS DISTINCT FROM OLD.desired_content
        OR NEW.delete_requested IS DISTINCT FROM OLD.delete_requested
        OR NEW.state IS DISTINCT FROM OLD.state
        OR NEW.checkpoint IS DISTINCT FROM OLD.checkpoint
        OR NEW.available_at IS DISTINCT FROM OLD.available_at THEN
        IF NEW.provider IS NULL THEN
            SELECT l.provider INTO NEW.provider
            FROM public.email_links l
            WHERE l.id = NEW.link_id;
        END IF;
        NEW.parked_at := NULL;
        NEW.blocked_until := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER email_mailbox_drafts_rearm
    BEFORE UPDATE OF link_id, generation, revision, desired_content,
        delete_requested, state, checkpoint, available_at ON email_mailbox_drafts
    FOR EACH ROW EXECUTE FUNCTION email_rearm_mailbox_draft();

-- A schedule change re-arms its draft. Schedule writers already lock the
-- message and then the schedule row; this keeps that order.
CREATE FUNCTION email_rearm_scheduled_mailbox_draft() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    draft_id uuid;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF (NEW.send_time, NEW.processing, NEW.sent)
            IS NOT DISTINCT FROM (OLD.send_time, OLD.processing, OLD.sent) THEN
            RETURN NULL;
        END IF;
    END IF;

    IF TG_OP = 'DELETE' THEN
        draft_id := OLD.message_id;
    ELSE
        draft_id := NEW.message_id;
    END IF;

    -- The join skips drafts whose link a mailbox cascade already deleted.
    -- Setting provider fires the provider trigger, which routes legacy drafts.
    UPDATE public.email_mailbox_drafts d
    SET provider = d.provider, parked_at = NULL, blocked_until = NULL
    FROM public.email_links l
    WHERE d.message_id = draft_id AND l.id = d.link_id
        AND d.state IN ('pending', 'running', 'synced')
        AND (d.provider IS NULL OR d.parked_at IS NOT NULL OR d.blocked_until IS NOT NULL);
    RETURN NULL;
END;
$$;
CREATE TRIGGER email_scheduled_messages_rearm_draft
    AFTER INSERT OR UPDATE OF send_time, processing, sent OR DELETE
    ON email_scheduled_messages
    FOR EACH ROW EXECUTE FUNCTION email_rearm_scheduled_mailbox_draft();

-- action_id groups the commands of one user action; older rows keep NULL.
ALTER TABLE email_mailbox_commands
    ADD COLUMN provider email_user_provider_enum,
    ADD COLUMN parked_at TIMESTAMPTZ,
    ADD COLUMN blocked_until TIMESTAMPTZ,
    ADD COLUMN action_id UUID;
CREATE TRIGGER email_mailbox_commands_derive_provider
    BEFORE INSERT OR UPDATE OF link_id, provider ON email_mailbox_commands
    FOR EACH ROW EXECUTE FUNCTION email_set_mailbox_work_provider();

CREATE FUNCTION email_rearm_mailbox_command() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.link_id IS DISTINCT FROM OLD.link_id
        OR NEW.generation IS DISTINCT FROM OLD.generation
        OR NEW.intent IS DISTINCT FROM OLD.intent
        OR NEW.status IS DISTINCT FROM OLD.status
        OR NEW.available_at IS DISTINCT FROM OLD.available_at THEN
        NEW.parked_at := NULL;
        NEW.blocked_until := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER email_mailbox_commands_rearm
    BEFORE UPDATE OF link_id, generation, intent, status, available_at
    ON email_mailbox_commands
    FOR EACH ROW EXECUTE FUNCTION email_rearm_mailbox_command();

-- Command targets copy their parent command's ordering facts so one index
-- finds unfinished predecessors on the same message. They are index facts,
-- not a second authority. Writers lock a command before its targets; this file
-- already holds the command table's lock from the ALTER above, so it keeps
-- that order while installing the triggers and filling in-flight targets.
ALTER TABLE email_mailbox_command_targets
    ADD COLUMN parent_link_id UUID,
    ADD COLUMN parent_generation BIGINT,
    ADD COLUMN parent_accepted_order BIGINT,
    ADD COLUMN parent_unfinished BOOLEAN;

CREATE FUNCTION email_derive_mailbox_command_target() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    SELECT command.link_id, command.generation, command.accepted_order,
        command.status IN ('pending', 'running', 'confirming')
    INTO NEW.parent_link_id, NEW.parent_generation,
        NEW.parent_accepted_order, NEW.parent_unfinished
    FROM email_mailbox_commands command
    WHERE command.id = NEW.command_id
    FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'mailbox command target has no parent'
            USING ERRCODE = '23503';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER email_mailbox_command_targets_derive_facts
    BEFORE INSERT ON email_mailbox_command_targets
    FOR EACH ROW EXECUTE FUNCTION email_derive_mailbox_command_target();

CREATE FUNCTION email_follow_mailbox_command_target_parent() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    UPDATE email_mailbox_command_targets target
    SET parent_link_id = NEW.link_id,
        parent_generation = NEW.generation,
        parent_accepted_order = NEW.accepted_order,
        parent_unfinished = NEW.status IN ('pending', 'running', 'confirming')
    WHERE target.command_id = NEW.id
        AND (target.parent_link_id, target.parent_generation,
             target.parent_accepted_order, target.parent_unfinished)
            IS DISTINCT FROM
            (NEW.link_id, NEW.generation, NEW.accepted_order,
             NEW.status IN ('pending', 'running', 'confirming'));
    RETURN NULL;
END;
$$;
-- Claiming or confirming a command doesn't change whether it is unfinished,
-- so those frequent transitions don't touch its targets.
CREATE TRIGGER email_mailbox_command_targets_follow_parent
    AFTER UPDATE OF status, generation, link_id ON email_mailbox_commands
    FOR EACH ROW WHEN (
        NEW.link_id IS DISTINCT FROM OLD.link_id
        OR NEW.generation IS DISTINCT FROM OLD.generation
        OR (NEW.status IN ('pending', 'running', 'confirming'))
            IS DISTINCT FROM (OLD.status IN ('pending', 'running', 'confirming'))
    ) EXECUTE FUNCTION email_follow_mailbox_command_target_parent();

-- Fill only in-flight targets; terminal history keeps NULL facts.
UPDATE email_mailbox_command_targets target
SET (parent_link_id, parent_generation, parent_accepted_order, parent_unfinished) = (
    SELECT command.link_id, command.generation, command.accepted_order, true
    FROM email_mailbox_commands command WHERE command.id = target.command_id
)
WHERE target.command_id = ANY(ARRAY(
    SELECT id FROM email_mailbox_commands
    WHERE status IN ('pending', 'running', 'confirming')
));

-- Work set aside after a decode or budget failure: identity and a closed
-- failure class only, never provider or user data.
CREATE TABLE email_mailbox_work_quarantine (
    work TEXT NOT NULL CHECK (work IN ('commands', 'drafts', 'projection')),
    work_id UUID NOT NULL,
    link_id UUID NOT NULL REFERENCES email_links(id) ON DELETE CASCADE,
    reason TEXT NOT NULL CHECK (reason IN (
        'decode', 'probe_budget', 'probe_accounting', 'missing_disposition'
    )),
    quarantined_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    cleanup_at TIMESTAMPTZ,
    PRIMARY KEY (work, work_id)
);
CREATE INDEX email_mailbox_work_quarantine_cleanup
    ON email_mailbox_work_quarantine (cleanup_at, work_id)
    WHERE cleanup_at IS NOT NULL;

-- IMAP host catch-up

-- One fleet-wide catch-up cursor. No link FK: deleted or stale streams are
-- skipped without retaining mailbox ids.
CREATE TABLE email_imap_host_catchup (
    id SMALLINT PRIMARY KEY CHECK (id = 1),
    mode TEXT NOT NULL DEFAULT 'startup' CHECK (mode IN ('startup', 'pending')),
    stream_after UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    startup_requested_at TIMESTAMPTZ DEFAULT now(),
    last_startup_completed_at TIMESTAMPTZ,
    cycle_started_at TIMESTAMPTZ,
    lease_id UUID,
    lease_until TIMESTAMPTZ,
    available_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    batches BIGINT NOT NULL DEFAULT 0 CHECK (batches >= 0),
    streams_scanned BIGINT NOT NULL DEFAULT 0 CHECK (streams_scanned >= 0),
    streams_woken BIGINT NOT NULL DEFAULT 0 CHECK (streams_woken >= 0),
    streams_deferred BIGINT NOT NULL DEFAULT 0 CHECK (streams_deferred >= 0),
    streams_failed BIGINT NOT NULL DEFAULT 0 CHECK (streams_failed >= 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((lease_id IS NULL) = (lease_until IS NULL))
);
INSERT INTO email_imap_host_catchup (id) VALUES (1);

-- Streams whose wake was skipped because they were locked. No FK, so a retry
-- doesn't first take the stream's lock; missing ids are dropped on retry.
CREATE TABLE email_imap_host_catchup_deferred (
    stream_id UUID PRIMARY KEY,
    available_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX email_imap_host_catchup_deferred_due
    ON email_imap_host_catchup_deferred (available_at, stream_id);
