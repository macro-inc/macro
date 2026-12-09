---
pr: 427
title: "fix(calendar): show reminder times in the recipient's time zone"
date: 2026-12-09
area: "calendar"
crates:
  - "calendar_events"
  - "docs"
paths:
  - ".sqlx/query-295f85ccd5fc8c71662f08427a964cc5f7de7048afa84917e186067ce56a459d.json"
  - ".sqlx/query-405dba907480b6b036123ebe6ff431424eb3b540c0be03cd6e81ddc40efed777.json"
  - "apps/docs/product/calendar.mdx"
  - "crates/calendar/calendar_events/core/src/models.rs"
  - "crates/calendar/calendar_events/core/src/reminder_dispatch.rs"
  - "crates/calendar/calendar_events/core/src/reminder_dispatch/test.rs"
  - "crates/calendar/calendar_events/core/src/service.rs"
  - "crates/calendar/calendar_events/core/src/time_zone.rs"
  - "crates/calendar/calendar_events/core/src/time_zone/test.rs"
  - "crates/calendar/calendar_events/outbound/src/notification_notifier.rs"
  - "crates/calendar/calendar_events/outbound/src/notification_notifier/test.rs"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test.rs"
  - "postmortems/2026/2026-12-09-pr427-show-reminder-times-in-the-recipient-s-time-zone.md"
severity: user-facing
source: written
---

# fix(calendar): show reminder times in the recipient's time zone

[#427](https://github.com/macro-inc/macro-internal/pull/427).

## Symptom

Calendar reminder push alerts and reminder emails showed the event's time in the zone the event was created in, not the recipient's. A 5:00 PM New York meeting that a guest on Pacific time had booked through a booking page alerted a New York recipient as "2:00 PM – 2:30 PM". The alert fired at the right moment.

## Root cause

The server renders a reminder's clock times once, from the `time_zone` in its notification metadata. `find_due_reminder` set that zone to `event.time_zone`, else the event calendar's zone, and never read the recipient's own zone. That zone is their **Your time zone** setting in `calendar_time_zone_preferences`, else their primary calendar's. An event's zone belongs to whoever created it, and a booking page writes the guest's zone onto the event it books.

## Fix

`ReminderTimeZones::resolve` picks the recipient's zone through the same helper as `TimeZoneFacts::resolve`, and falls back to the event's zone, then its calendar's, only when the recipient has none. `find_due_reminder` reads the setting and the primary calendar zone in its existing statement. The notifier sends the resolved IANA name, and the `deliver` span records which source answered.

## How it was found

User reports of reminders showing another person's clock time, confirmed by reading the reminder dispatch path.

## Prevention

Core tests cover the resolution order, a Postgres test covers a booked event on a non-primary calendar carrying the guest's zone with and without a recipient setting, and notifier tests check the rendered push and email body. The resolver shares `TimeZoneFacts`' helper for the order. The reminder query copies `time_zone_facts`' primary-calendar lookup, and the Postgres test asserts the two read the same setting and zone.

## Prior art

- [#13779](https://github.com/macro-inc/macro/pull/13779): surfaces that kept their own default zone after the per-person setting arrived showed the wrong zone; every reader has to move onto the person's zone.
- [#8275](https://github.com/macro-inc/macro/pull/8275): a booking form showed times in the host's zone instead of the viewer's.
- [#8302](https://github.com/macro-inc/macro/pull/8302): the host's date and zone were used where the guest's were meant.
- [#14142](https://github.com/macro-inc/macro/pull/14142): a failed read of the person's zone must not count as "no zone"; here the zone is read in the reminder's own statement, so a failed read fails the delivery and it retries.
