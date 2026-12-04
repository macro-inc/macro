---
pr: 10718
title: "fix(calendar): keep booking pages up through a brief calendar sync failure"
date: 2026-11-13
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_scheduling"
  - "macro_db_client"
paths:
  - ".sqlx/query-10d7051a24caaa17c5357a599f237eef609feaa7a34b192482206fdbdafe07a8.json"
  - ".sqlx/query-3a759769df5817ef28a7efd4de7f2e841e0441b1b03dd4e245fc31b6635c26fa.json"
  - ".sqlx/query-3baae6683f910607b668ebc171afef4e6aac9d494ba109087b298b3185f23f0d.json"
  - ".sqlx/query-41955712a0d250207a90771a3ea05be5f253b6caf4d8aa34ba1b925e5f6a6d40.json"
  - ".sqlx/query-7c7762d3f6eec9f0cc867fd3be9f6224c323ab0cfc40b4caf0ce8ca47c4a0da7.json"
  - ".sqlx/query-b2b196c5839b63ba97e8ef173c038657ee4e7b2d9516b1723b4e54092e6ec910.json"
  - ".sqlx/query-e8f5a952086b2d9a997a90947ac7e37e797b557fa5db5322d9874c24316954af.json"
  - ".sqlx/query-efae87e3ab644d9f07a4043e2df6acc2f791657ef69b764b7bcb59a660a7d19e.json"
  - ".sqlx/query-fa82211d0cf5d00121eec839aac806343574de80a16c0f87a9814e31a1bbf2f6.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/sync_health.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/changes.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/sync_health.rs"
  - "crates/calendar_scheduling/AGENTS.md"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services/sync_health.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services/test.rs"
  - "crates/macro_db_client/migrations/20261113163021_calendar_sync_error_kind.sql"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep booking pages up through a brief calendar sync failure

[#10718](https://github.com/macro-inc/macro/pull/10718), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

`MacroCalendars::busy` refused a host's whole availability when any of their calendars showed a sync error, or any of their accounts was still syncing. The public booking page then shows "Availability could not be loaded" and no slots. A provider blip on one calendar (Microsoft Graph answering 502/503/504 for a test mailbox on dev) took a host's booking page down for hours while their other calendars were healthy, and a calendar with Busy turned off (#10476) could block booking although it cannot change the host's availability.

## Fix

Booking now checks each calendar that counts toward the host's busy time:

| Calendar state | Before | After |
| --- | --- | --- |
| Busy off, any sync state | refuses | never blocks |
| Counts, transient failure, last successful sync within 45 minutes | refuses (once badged, after 3 failures) | serves availability from its stored events |
| Counts, transient failure past 45 minutes | refuses | refuses |
| Counts, permanent failure | refuses once badged | refuses at the first failure |
| Counts, grant lost (reauthorization) | refuses once badged on Outlook; served stale data on Google | refuses at once |
| Counts, never synced | refused through the account's syncing state | refuses |
| Account catching up only on Busy-off calendars | refuses | serves |
| An inbox whose first sync has not listed its calendars | refuses | refuses |

The calendar a booking is written to must still be a writable primary calendar whose grant works; a transient sync failure does not stop that write, and a write that fails goes through the existing recovery queue. Booking availability, reschedule slots, the agent's booking tools, forms bookings and attaching a booking link to a form all go through the same check (`calendar_scheduling/src/outbound/macro_services/sync_health.rs`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
