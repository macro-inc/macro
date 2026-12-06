-- A notification about a company or contact merged away is filed under the
-- record that stays, or the notifications inbox, which lists only records that
-- exist, never lists it. A merge refiles the notifications it finds. These are
-- queued, and a backlog can deliver one minutes after the merge, or while it
-- commits, so the insert files it too.
--
-- The lookup locks the record FOR KEY SHARE. A merge locks its records FOR
-- UPDATE before it refiles, which conflicts: if the merge locked first, the
-- insert waits for it to commit and then finds the record gone and its alias;
-- if the insert locked first, the merge waits for it and then refiles it.
-- Ordinary record updates take no conflicting lock. An alias names the last
-- record its retired id went into. A record deleted without a merge has no
-- alias and keeps its notifications as they are.

SET LOCAL lock_timeout = '5s';

CREATE FUNCTION file_crm_notification_under_surviving_record()
    RETURNS TRIGGER
    LANGUAGE PLPGSQL
    AS
$$
    DECLARE
        record_id uuid;
        survivor uuid;
    BEGIN
        -- Record ids are uuids; anything else names no record and goes in as
        -- it is, rather than failing every retry of its queued delivery.
        IF NEW.event_item_id !~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' THEN
            RETURN NEW;
        END IF;
        record_id := NEW.event_item_id::uuid;
        IF NEW.event_item_type = 'crm_contact' THEN
            PERFORM 1 FROM crm_contacts WHERE id = record_id FOR KEY SHARE;
            IF FOUND THEN
                RETURN NEW;
            END IF;
            SELECT contact_id INTO survivor
            FROM crm_contact_aliases
            WHERE retired_id = record_id;
        ELSE
            PERFORM 1 FROM crm_companies WHERE id = record_id FOR KEY SHARE;
            IF FOUND THEN
                RETURN NEW;
            END IF;
            SELECT company_id INTO survivor
            FROM crm_company_aliases
            WHERE retired_id = record_id;
        END IF;
        IF survivor IS NOT NULL THEN
            NEW.event_item_id := survivor::text;
        END IF;
        RETURN NEW;
    END;
$$;

CREATE TRIGGER crm_notification_surviving_record
    BEFORE INSERT ON notification
    FOR EACH ROW
    WHEN (NEW.event_item_type IN ('crm_contact', 'crm_company'))
    EXECUTE FUNCTION file_crm_notification_under_surviving_record();
