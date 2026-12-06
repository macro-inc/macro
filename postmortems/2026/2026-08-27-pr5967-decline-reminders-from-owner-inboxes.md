---
pr: 5967
title: "fix(calendar): decline reminders from owner inboxes"
date: 2026-08-27
area: "calendar"
crates:
  - "calendar_events"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-dd4f3ff26fd5c8c3f30f135559175d052a10ea7ef88c811c0dec8508bfc5d09a.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(calendar): decline reminders from owner inboxes

[#5967](https://github.com/macro-inc/macro/pull/5967), merged 2026-08-27.

## Symptom

On shared calendars, a coworker's declined RSVP could suppress a reminder for the event owner.

## Root cause

`find_due_reminder` used the stored attendee `is_self` flag, which can identify a coworker on a shared event.

## Fix

Join attendees to inboxes owned by the event owner in `calendar_events/src/outbound/pg.rs`. Apply the check to series and override attendees while retaining the stored provider flag.

## How it was found

_not recorded_

## Prevention

Add `reminder_decline_follows_owner_inbox_not_calendar_self` and update `stale_and_declined_firings_resolve_safely` in the calendar repository tests.

## Prior art

- [#5892](https://github.com/macro-inc/macro/pull/5892): separated the acting user's RSVP identity from the calendar owner's identity.
