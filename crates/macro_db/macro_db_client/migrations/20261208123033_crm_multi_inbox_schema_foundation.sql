-- Step 1 multi-inbox and promoted shared-inbox schema preparation.
-- Additive only: preserves existing primary keys, ON CONFLICT (team_id, user_id)
-- writers, and all deployed behavior. All affected tables are tiny (<= ~250 rows
-- in production and <= ~50 rows in dev), so generated columns, single-statement
-- outbox backfill, plain constraints, and transactional indexes complete in
-- milliseconds and roll back atomically on failure.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '30s';

-- Lock crm_email_backfill_outbox before crm_email_consent to match outbox.rs
-- lock order (crm_email_backfill_outbox -> crm_email_consent).
ALTER TABLE crm_email_backfill_outbox
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD COLUMN mailbox_link_id UUID,
    ADD CONSTRAINT crm_email_backfill_outbox_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_consent
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD CONSTRAINT crm_email_consent_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_policy_work
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD CONSTRAINT crm_email_policy_work_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_policy_previews
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD CONSTRAINT crm_email_policy_previews_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_rule_revisions
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD CONSTRAINT crm_email_rule_revisions_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_policy_audit
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD COLUMN actor_user_id TEXT,
    ADD CONSTRAINT crm_email_policy_audit_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_policy_idempotency
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD CONSTRAINT crm_email_policy_idempotency_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_thread_exclusions
    ADD COLUMN owner_kind TEXT NOT NULL DEFAULT 'member',
    ADD COLUMN member_user_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'member' THEN user_id END) STORED,
    ADD COLUMN shared_macro_id TEXT GENERATED ALWAYS AS (CASE WHEN owner_kind = 'shared' THEN user_id END) STORED,
    ADD CONSTRAINT crm_email_thread_exclusions_owner_kind_check CHECK (owner_kind IN ('member', 'shared'));

ALTER TABLE crm_email_policy_source_events
    ADD COLUMN after_link_id UUID,
    ADD CONSTRAINT crm_email_policy_source_events_after_link_check CHECK (
        after_link_id IS NULL OR (source_kind = 'team' AND after_user_id IS NOT NULL)
    );

-- Backfill mailbox_link_id for existing outbox rows: modern rows (link_id IS
-- NOT NULL) keep their pinned link_id, while legacy rows (link_id IS NULL)
-- follow the member's live consent link (preferring primary) else primary link,
-- matching the legacy outbox worker's consent + primary-link eligibility check.
-- Prune only rows whose resolved link does not exist in email_links (modern
-- rows targeting a deleted link, or legacy rows with no live consent/primary
-- link — both discarded by the outbox worker).
WITH resolved AS (
    SELECT
        o.ctid AS row_id,
        CASE
            WHEN o.link_id IS NOT NULL THEN
                (SELECT l.id FROM email_links l WHERE l.id = o.link_id)
            ELSE COALESCE(
                (SELECT c.link_id
                 FROM crm_email_consent c
                 JOIN email_links l ON l.id = c.link_id
                 WHERE c.team_id = o.team_id AND c.user_id = o.user_id
                 ORDER BY l.is_primary DESC, (l.deleting_at IS NOT NULL), c.updated_at DESC, c.link_id
                 LIMIT 1),
                (SELECT l.id FROM email_links l
                 WHERE l.macro_id = o.user_id AND l.is_primary
                 ORDER BY (l.deleting_at IS NOT NULL), l.id
                 LIMIT 1)
            )
        END AS resolved_link_id
    FROM crm_email_backfill_outbox o
), filled AS (
    UPDATE crm_email_backfill_outbox o
    SET mailbox_link_id = resolved.resolved_link_id
    FROM resolved
    WHERE o.ctid = resolved.row_id
      AND resolved.resolved_link_id IS NOT NULL
)
DELETE FROM crm_email_backfill_outbox o
USING resolved
WHERE o.ctid = resolved.row_id
  AND resolved.resolved_link_id IS NULL;

ALTER TABLE crm_email_backfill_outbox
    ALTER COLUMN mailbox_link_id SET NOT NULL,
    ADD CONSTRAINT crm_email_backfill_outbox_mailbox_link_match
        CHECK (link_id IS NULL OR mailbox_link_id = link_id);

-- Trigger required solely because a generated column cannot query crm_email_consent
-- or email_links when an existing deployed writer omits or clears link_id on legacy
-- outbox rows:
-- - Modern write (NEW.link_id IS NOT NULL): pin mailbox_link_id := NEW.link_id.
-- - Legacy write (NEW.link_id IS NULL, INSERT or UPDATE): refresh mailbox_link_id
--   from live consent (preferring primary) else live primary link so converting or
--   overwriting an existing row never leaves a stale mailbox_link_id pointing at an
--   old link. If no live link resolves, preserve any non-null NEW.mailbox_link_id
--   (never setting the NOT NULL column to NULL on UPDATE; an INSERT omitting
--   mailbox_link_id with no resolvable link fails NOT NULL instead of queuing a
--   dead orphan).
CREATE FUNCTION crm_email_backfill_outbox_sync_mailbox_link() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
DECLARE
    resolved_link_id UUID;
BEGIN
    IF NEW.link_id IS NOT NULL THEN
        IF NEW.mailbox_link_id IS DISTINCT FROM NEW.link_id THEN
            NEW.mailbox_link_id := NEW.link_id;
        END IF;
    ELSE
        SELECT c.link_id INTO resolved_link_id
        FROM crm_email_consent c
        JOIN email_links l ON l.id = c.link_id
        WHERE c.team_id = NEW.team_id AND c.user_id = NEW.user_id
        ORDER BY l.is_primary DESC, (l.deleting_at IS NOT NULL), c.updated_at DESC, c.link_id
        LIMIT 1;
        IF resolved_link_id IS NULL THEN
            SELECT l.id INTO resolved_link_id
            FROM email_links l
            WHERE l.macro_id = NEW.user_id AND l.is_primary
            ORDER BY (l.deleting_at IS NOT NULL), l.id
            LIMIT 1;
        END IF;
        IF resolved_link_id IS NOT NULL THEN
            NEW.mailbox_link_id := resolved_link_id;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER crm_email_backfill_outbox_06_mailbox_link
    BEFORE INSERT OR UPDATE ON crm_email_backfill_outbox
    FOR EACH ROW EXECUTE FUNCTION crm_email_backfill_outbox_sync_mailbox_link();

-- Keep legacy (link_id IS NULL) member outbox rows aligned when a member's
-- primary consent link moves to a replacement mailbox, so purging the old link
-- cannot cascade-delete queued legacy work whose consent still points to a live
-- primary link.
CREATE FUNCTION crm_email_consent_sync_legacy_outbox_link() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.owner_kind = 'member'
       AND EXISTS (SELECT 1 FROM email_links l WHERE l.id = NEW.link_id AND l.is_primary) THEN
        UPDATE crm_email_backfill_outbox o
        SET mailbox_link_id = NEW.link_id
        WHERE o.team_id = NEW.team_id
          AND o.user_id = NEW.user_id
          AND o.owner_kind = 'member'
          AND o.link_id IS NULL
          AND o.mailbox_link_id IS DISTINCT FROM NEW.link_id
          AND NOT EXISTS (
              SELECT 1 FROM crm_email_backfill_outbox existing
              WHERE existing.team_id = NEW.team_id
                AND existing.mailbox_link_id = NEW.link_id
          );
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER crm_email_consent_20_sync_legacy_outbox
    AFTER INSERT OR UPDATE OF link_id ON crm_email_consent
    FOR EACH ROW EXECUTE FUNCTION crm_email_consent_sync_legacy_outbox_link();

-- Future per-mailbox primary keys and query/cascade indexes.
CREATE UNIQUE INDEX crm_email_consent_team_link_uidx
    ON crm_email_consent (team_id, link_id);
CREATE INDEX crm_email_consent_link_idx
    ON crm_email_consent (link_id);
CREATE UNIQUE INDEX crm_email_policy_work_team_link_uidx
    ON crm_email_policy_work (team_id, link_id);
CREATE UNIQUE INDEX crm_email_policy_previews_team_link_uidx
    ON crm_email_policy_previews (team_id, link_id);
CREATE INDEX crm_email_policy_previews_due_link
    ON crm_email_policy_previews (run_after, team_id, link_id)
    WHERE request_hash IS NOT NULL AND status IN ('pending', 'running');
CREATE UNIQUE INDEX crm_email_backfill_outbox_team_link_uidx
    ON crm_email_backfill_outbox (team_id, mailbox_link_id);
CREATE INDEX crm_email_backfill_outbox_mailbox_link_idx
    ON crm_email_backfill_outbox (mailbox_link_id);
CREATE INDEX crm_email_backfill_outbox_due_link
    ON crm_email_backfill_outbox (requested_at, team_id, mailbox_link_id);
CREATE INDEX crm_email_policy_audit_team_link_event_idx
    ON crm_email_policy_audit (team_id, link_id, event_id DESC);

-- Cascade indexes for discriminated member/shared ownership FKs.
CREATE INDEX crm_email_consent_member_owner_idx
    ON crm_email_consent (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_consent_shared_owner_idx
    ON crm_email_consent (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

CREATE INDEX crm_email_backfill_outbox_member_owner_idx
    ON crm_email_backfill_outbox (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_backfill_outbox_shared_owner_idx
    ON crm_email_backfill_outbox (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

CREATE INDEX crm_email_policy_work_member_owner_idx
    ON crm_email_policy_work (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_policy_work_shared_owner_idx
    ON crm_email_policy_work (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

CREATE INDEX crm_email_policy_previews_member_owner_idx
    ON crm_email_policy_previews (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_policy_previews_shared_owner_idx
    ON crm_email_policy_previews (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

CREATE INDEX crm_email_rule_revisions_member_owner_idx
    ON crm_email_rule_revisions (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_rule_revisions_shared_owner_idx
    ON crm_email_rule_revisions (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

CREATE INDEX crm_email_policy_audit_member_owner_idx
    ON crm_email_policy_audit (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_policy_audit_shared_owner_idx
    ON crm_email_policy_audit (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

CREATE INDEX crm_email_policy_idempotency_member_owner_idx
    ON crm_email_policy_idempotency (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_policy_idempotency_shared_owner_idx
    ON crm_email_policy_idempotency (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

CREATE INDEX crm_email_thread_exclusions_member_owner_idx
    ON crm_email_thread_exclusions (team_id, member_user_id)
    WHERE member_user_id IS NOT NULL;
CREATE INDEX crm_email_thread_exclusions_shared_owner_idx
    ON crm_email_thread_exclusions (shared_macro_id)
    WHERE shared_macro_id IS NOT NULL;

ANALYZE crm_email_backfill_outbox;
ANALYZE crm_email_consent;
ANALYZE crm_email_policy_work;
ANALYZE crm_email_policy_previews;
ANALYZE crm_email_rule_revisions;
ANALYZE crm_email_policy_audit;
ANALYZE crm_email_policy_idempotency;
ANALYZE crm_email_thread_exclusions;
ANALYZE crm_email_policy_source_events;
