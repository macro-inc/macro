-- Readers now show an automatic reply's issue only once it is marked. Mark
-- the replies already past the timeout, which readers showed until now.
UPDATE calendar_outlook_declines
SET unconfirmed_at = now()
WHERE confirmed_at IS NULL
  AND unconfirmed_at IS NULL
  AND submitted_at < now() - interval '5 minutes';

-- Until December 2026 Outlook discovery logged no change when a calendar left
-- the mailbox or gained or lost Teams meetings, and nothing logged an
-- automatic reply's issue, so a client holding a calendar cache can still list
-- a removed calendar, offer the wrong meetings, or miss the issue. Which caches
-- missed which change is unknown, so log an upsert for every visible Outlook
-- calendar on its inbox's link: every cache refetches those calendars, and the
-- calendar list with them, on its next sync. Counter locks are taken in link
-- order, as every calendar write takes them. A rerun logs each calendar again,
-- which costs clients one more refetch.
WITH logged AS (
    SELECT account.email_link_id AS link_id,
           calendar.id AS calendar_id,
           row_number() OVER (PARTITION BY account.email_link_id ORDER BY calendar.id) AS position,
           count(*) OVER (PARTITION BY account.email_link_id) AS total
    FROM calendars calendar
    JOIN calendar_accounts account ON account.id = calendar.account_id
    WHERE account.provider = 'outlook'
      AND account.sync_status <> 'disabled'
      AND NOT calendar.is_deleted
),
counters AS (
    INSERT INTO calendar_change_counters (link_id, seq)
    SELECT link_id, count(*)
    FROM logged
    GROUP BY link_id
    ORDER BY link_id
    ON CONFLICT (link_id) DO UPDATE
    SET seq = calendar_change_counters.seq + EXCLUDED.seq,
        updated_at = now()
    RETURNING link_id, seq
)
INSERT INTO calendar_change_log (link_id, seq, kind, calendar_id)
SELECT logged.link_id,
       counters.seq - logged.total + logged.position,
       3,
       logged.calendar_id
FROM logged
JOIN counters ON counters.link_id = logged.link_id;
