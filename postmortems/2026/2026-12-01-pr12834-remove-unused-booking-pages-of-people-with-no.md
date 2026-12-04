---
pr: 12834
title: "fix(scheduling): remove unused booking pages of people with no calendar"
date: 2026-12-01
area: "scheduling"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261201165416_calendarless_booking_page_removals.down.sql"
  - "crates/macro_db_client/migrations/20261201165416_calendarless_booking_page_removals.up.sql"
  - "crates/macro_db_client/migrations/20261201170119_delete_unused_calendarless_booking_pages.down.sql"
  - "crates/macro_db_client/migrations/20261201170119_delete_unused_calendarless_booking_pages.up.sql"
severity: user-facing
source: backfilled
---

# fix(scheduling): remove unused booking pages of people with no calendar

[#12834](https://github.com/macro-inc/macro/pull/12834), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Until #12792, the web app saved a default personal booking page for everyone who opened Calendar, whether or not they had a calendar. These pages' owners have no calendar that can take a booking, so every date a visitor picks shows "Availability could not be loaded" and nothing can be booked. #12792 stops new ones. This removes the existing ones that nobody touched, so their owners get a fresh default link (in their own time zone) when they connect a calendar.

**Merge only after a production release carrying #12792.** Before that, the old app recreates a deleted page the next time its owner opens Calendar.

## Fix

Two migrations:

1. `20261201165416_calendarless_booking_page_removals` creates `scheduling_profile_calendarless_removal`, which keeps each removed page (id, owner, revision, configuration). It has its own migration so its foreign key's lock on `"User"` is held only for the create.
2. `20261201170119_delete_unused_calendarless_booking_pages` deletes and records, in one statement, every personal page that still meets all of these when it runs:
   - its owner has no visible, primary, writable calendar on any inbox they own or are delegated (the set `calendar_scheduling`'s booking accounts read). A calendar that only needs reconnecting still counts, so those pages stay;
   - it holds exactly one enabled link in the auto-created shape (`"<name>'s Booking Link"`, its slug, 30 minutes, no location, Macro call or Google Meet);
   - it was saved only once (revision 1);
   - it has never had a booking.

Its down migration restores each page whose owner hasn't started a new one since. A page's id comes from its owner's user id, so the table holds at most one row per owner. Running the delete again after a partial restore updates that row rather than failing. The first migration's down drops the table.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
