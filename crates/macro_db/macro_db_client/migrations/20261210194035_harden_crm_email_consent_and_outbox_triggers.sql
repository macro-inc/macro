-- Tighten crm_email_consent ownership immutability on (team_id, user_id, owner_kind)
-- and harden the legacy outbox mailbox-link compatibility triggers so caller-chosen
-- mailbox_link_id values are never overwritten with disabled or disconnecting links.
SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE FUNCTION public.crm_guard_email_consent_incarnation()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
BEGIN
    IF TG_OP = 'INSERT' THEN
        -- Modern initialization is a disabled row, never an implicit grant.
        IF NEW.enabled OR NEW.selected_enabled OR NEW.mode <> 'all'
           OR NEW.active_rule_revision IS NOT NULL OR NEW.policy_version <> 0 THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Initialize contribution identity before granting consent';
        END IF;
    ELSE
        IF (NEW.team_id, NEW.user_id, NEW.owner_kind)
           IS DISTINCT FROM (OLD.team_id, OLD.user_id, OLD.owner_kind) THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Contribution ownership is immutable';
        END IF;
        -- Note: NEW.link_id immutability is deferred until post-rollout cleanup
        -- while single-row-per-user primary replacement remains active with
        -- multi-inbox enrollment disabled.
        IF OLD.consent_incarnation IS NOT NULL
           AND NEW.consent_incarnation IS DISTINCT FROM OLD.consent_incarnation THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Contribution incarnation is immutable';
        END IF;
        IF OLD.consent_incarnation IS NULL AND NEW.consent_incarnation IS NOT NULL
           AND (NEW.link_id, NEW.mode, NEW.enabled, NEW.selected_enabled,
                NEW.active_rule_revision, NEW.policy_version)
               IS DISTINCT FROM
               (OLD.link_id, OLD.mode, OLD.enabled, OLD.selected_enabled,
                OLD.active_rule_revision, OLD.policy_version) THEN
            RAISE EXCEPTION USING ERRCODE = '55000',
                MESSAGE = 'Initialize contribution identity without changing consent';
        END IF;
    END IF;
    RETURN NEW;
END;
$function$;

DROP TRIGGER crm_email_consent_15_incarnation_update ON crm_email_consent;
CREATE TRIGGER crm_email_consent_15_incarnation_update
    BEFORE UPDATE OF team_id, user_id, owner_kind, consent_incarnation
    ON crm_email_consent
    FOR EACH ROW
    EXECUTE FUNCTION crm_guard_email_consent_incarnation();

CREATE OR REPLACE FUNCTION public.crm_email_backfill_outbox_sync_mailbox_link()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
DECLARE
    resolved_link_id UUID;
BEGIN
    IF NEW.link_id IS NOT NULL THEN
        IF NEW.mailbox_link_id IS DISTINCT FROM NEW.link_id THEN
            NEW.mailbox_link_id := NEW.link_id;
        END IF;
    ELSIF NEW.mailbox_link_id IS NULL THEN
        SELECT c.link_id INTO resolved_link_id
        FROM crm_email_consent c
        JOIN email_links l ON l.id = c.link_id
        WHERE c.team_id = NEW.team_id AND c.user_id = NEW.user_id
        ORDER BY (c.enabled OR c.selected_enabled) DESC,
                 (c.consent_incarnation IS NULL) DESC,
                 (l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth) DESC,
                 l.is_primary DESC,
                 (l.deleting_at IS NOT NULL),
                 c.updated_at DESC,
                 c.link_id
        LIMIT 1;
        IF resolved_link_id IS NULL THEN
            SELECT l.id INTO resolved_link_id
            FROM email_links l
            WHERE l.macro_id = NEW.user_id AND l.is_primary
            ORDER BY (l.deleting_at IS NULL AND l.disconnect_requested_at IS NULL AND NOT l.needs_reauth) DESC,
                     (l.deleting_at IS NOT NULL),
                     l.updated_at DESC,
                     l.id
            LIMIT 1;
        END IF;
        IF resolved_link_id IS NOT NULL THEN
            NEW.mailbox_link_id := resolved_link_id;
        END IF;
    END IF;
    RETURN NEW;
END;
$function$;

CREATE OR REPLACE FUNCTION public.crm_email_consent_sync_legacy_outbox_link()
RETURNS trigger
LANGUAGE plpgsql
AS $function$
BEGIN
    IF NEW.owner_kind = 'member'
       AND NEW.enabled
       AND NEW.consent_incarnation IS NULL
       AND EXISTS (
           SELECT 1
           FROM email_links l
           WHERE l.id = NEW.link_id
             AND l.is_primary
             AND l.deleting_at IS NULL
             AND l.disconnect_requested_at IS NULL
             AND NOT l.needs_reauth
       ) THEN
        UPDATE crm_email_backfill_outbox o
        SET mailbox_link_id = NEW.link_id
        WHERE o.team_id = NEW.team_id
          AND o.member_user_id = NEW.user_id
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
$function$;
