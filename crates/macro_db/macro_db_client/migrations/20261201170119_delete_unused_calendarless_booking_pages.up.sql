SET LOCAL lock_timeout = '1s';

-- The web app used to save a default personal booking page for everyone who
-- opened Calendar, calendar or not. A page whose owner has no calendar that can
-- take bookings offers no times, and the app no longer creates one until a
-- calendar is connected. This removes the pages nobody touched: one link still
-- in the auto-created shape, saved once, never booked, and an owner with no
-- primary writable calendar on any inbox they own or are delegated (the set
-- `calendar_scheduling`'s booking accounts read). A calendar that only needs
-- reconnecting still counts, so those pages stay. Each condition is checked
-- again here, so a page that changed since the count was taken is kept.
--
-- Each removed page is kept in scheduling_profile_calendarless_removal so the
-- down migration can restore it.
WITH removed AS (
    DELETE FROM scheduling_profile p
    WHERE p.user_id IS NOT NULL
      AND p.team_id IS NULL
      AND p.revision = 1
      AND jsonb_typeof(p.configuration -> 'eventTypes') = 'array'
      AND jsonb_array_length(p.configuration -> 'eventTypes') = 1
      AND p.configuration -> 'eventTypes' -> 0 -> 'enabled' = 'true'::jsonb
      AND p.configuration -> 'eventTypes' -> 0 ->> 'title' LIKE '%''s Booking Link'
      AND p.configuration -> 'eventTypes' -> 0 ->> 'slug' = left(
            regexp_replace(
              regexp_replace(
                lower(normalize(lower(p.configuration -> 'eventTypes' -> 0 ->> 'title'), NFKD)),
                '[^a-z0-9]+', '-', 'g'),
              '^-|-$', '', 'g'),
            80)
      AND p.configuration -> 'eventTypes' -> 0 -> 'durationMinutes' = '30'::jsonb
      AND p.configuration -> 'eventTypes' -> 0 ->> 'location' = ''
      AND (
            (coalesce(p.configuration -> 'eventTypes' -> 0 -> 'macroCall', 'false'::jsonb) = 'true'::jsonb
             AND coalesce(p.configuration -> 'eventTypes' -> 0 -> 'googleMeet', 'false'::jsonb) = 'false'::jsonb)
         OR (coalesce(p.configuration -> 'eventTypes' -> 0 -> 'macroCall', 'false'::jsonb) = 'false'::jsonb
             AND coalesce(p.configuration -> 'eventTypes' -> 0 -> 'googleMeet', 'false'::jsonb) = 'true'::jsonb)
          )
      AND NOT EXISTS (SELECT 1 FROM scheduling_booking b WHERE b.profile_id = p.id)
      AND NOT EXISTS (
            SELECT 1
            FROM email_links l
            JOIN calendar_accounts a ON a.email_link_id = l.id
            JOIN calendars c ON c.account_id = a.id
            WHERE l.macro_id = p.user_id
              AND a.sync_status <> 'disabled'
              AND NOT c.is_deleted
              AND c.is_primary
              AND c.access_role IN ('owner', 'writer'))
      AND NOT EXISTS (
            SELECT 1
            FROM macro_user_links d
            JOIN email_links l ON l.id = d.link_id
            JOIN calendar_accounts a ON a.email_link_id = l.id
            JOIN calendars c ON c.account_id = a.id
            WHERE d.primary_macro_id = p.user_id
              AND a.sync_status <> 'disabled'
              AND NOT c.is_deleted
              AND c.is_primary
              AND c.access_role IN ('owner', 'writer'))
    RETURNING p.id, p.user_id, p.revision, p.configuration
)
INSERT INTO scheduling_profile_calendarless_removal (id, user_id, revision, configuration)
SELECT id, user_id, revision, configuration FROM removed
ON CONFLICT (id) DO UPDATE SET
    revision = EXCLUDED.revision,
    configuration = EXCLUDED.configuration,
    removed_at = now();
