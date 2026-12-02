SET LOCAL lock_timeout = '1s';

-- A person's default time zone, which every server reader of "this person's
-- zone" takes before their primary calendar's (calendar_events' time_zone_facts):
-- agents' current time, routine runs, calendar tools, Focus. A missing row or a
-- NULL zone falls back to the primary calendar. Macro's own value: nothing
-- writes it to Google or Outlook. ask_to_update is the person's switch for the
-- prompt the web shows when their device's zone differs.
CREATE TABLE calendar_time_zone_preferences (
    user_id text PRIMARY KEY REFERENCES "User"(id) ON DELETE CASCADE,
    time_zone text CHECK (time_zone <> ''),
    ask_to_update boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now()
);
