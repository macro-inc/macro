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
source: enriched
---

# fix(scheduling): remove unused booking pages of people with no calendar

[#12834](https://github.com/macro-inc/macro/pull/12834), merged 2026-12-01.

## Symptom

Visitors to an automatically created booking page for a person without a calendar saw Availability could not be loaded for every date.

## Root cause

Opening Calendar previously saved a default booking page even if the owner had no calendar that could accept bookings.

## Fix

Create a removal archive in migration `20261201165416` and delete only unused default pages with no bookable calendar in migration `20261201170119`. The down migration restores eligible archived pages.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#12792](https://github.com/macro-inc/macro/pull/12792): stopped creating these default pages for people without a calendar.
