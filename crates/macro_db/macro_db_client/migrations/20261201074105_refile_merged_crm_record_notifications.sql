-- A merge now files the notifications about a company or contact it retires
-- under the record that stays, and so does every notification inserted since
-- the previous migration. Do the same for merges committed before, whose
-- notifications still name a record that no longer exists, so the
-- notifications inbox, which lists only records that exist, lists them again.
-- An alias names the last record its retired id went into.
-- Bounded by the aliases: each probes idx_notification_event_type_id for the
-- notifications it names, and each of those reaches its recipients' rows
-- through idx_user_notification_notification. The recipients' copies of the
-- entity move with the notification, or entity reads would miss them.
-- Fail fast instead of queueing notification writes behind a lock wait.
SET LOCAL lock_timeout = '5s';

WITH retired AS (
    SELECT 'crm_contact'::text AS entity_type, retired_id::text AS retired, contact_id::text AS stays
    FROM crm_contact_aliases
    UNION ALL
    SELECT 'crm_company'::text, retired_id::text, company_id::text
    FROM crm_company_aliases
), refiled AS (
    UPDATE notification n
    SET event_item_id = r.stays
    FROM retired r
    WHERE n.event_item_type = r.entity_type
      AND n.event_item_id = r.retired
    RETURNING n.id, n.event_item_id
)
UPDATE user_notification un
SET event_item_id = refiled.event_item_id
FROM refiled
WHERE un.notification_id = refiled.id;
