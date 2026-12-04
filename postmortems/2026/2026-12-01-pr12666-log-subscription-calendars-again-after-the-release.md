---
pr: 12666
title: "fix(calendar): log subscription calendars again after the release"
date: 2026-12-01
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/macro_db_client/migrations/20261201001618_log_subscription_calendars_after_release.sql"
severity: user-facing
source: backfilled
---

# fix(calendar): log subscription calendars again after the release

[#12666](https://github.com/macro-inc/macro/pull/12666), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

#12107 started marking Google calendars added by URL and Outlook calendars subscribed from the web as subscriptions, and its migration `20261124224228` logged an `UpsertCalendar` for every visible Google calendar added by URL so calendar caches refetch them. Migrations run before services roll: a browser that synced the log while an older instance still answered the refetch got `isSubscription: false`, moved past the entry, and keeps showing the calendar without the subscription icon until something else changes it. Outlook web subscriptions had the same window whenever discovery on a newer instance logged the mark and an older instance answered. Every production instance now reads both marks, so logging them once more closes the gap.

## Fix

- `20261201001618_log_subscription_calendars_after_release.sql` logs an `UpsertCalendar` for every visible (not deleted, account not disabled) Google calendar under `@import.calendar.google.com` and every visible Outlook calendar with `web_subscription`, in link order as `20261124224228` and `20261105002046` do.
- `the_release_backfill_logs_each_visible_subscription_calendar` runs the migration over an Outlook mailbox and a Google inbox and checks that only the visible subscription calendars log, not removed ones, system calendars or a colleague's calendar.
- `crates/calendar_events/AGENTS.md`: the rule for shipping a read change with a log migration now says to merge that migration only after the release carrying the read is live, or log again then.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
