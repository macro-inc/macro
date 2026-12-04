---
pr: 5533
title: "fix(calendar): preserve per-occurrence RSVP state and scope event responses"
date: 2026-08-10
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-2174a00b6587755c83f5f0008950918ae8b8b8d00d05857cb8a78e8bd0a71dd0.json"
  - ".sqlx/query-e0117e2e48606652ecd1faed86e4587a33bb66157bef8596808c956009c4031e.json"
  - ".sqlx/query-ffcc4591da041c08fc2e723ceca3760965b14e07eb07a0f5bc7d304de66187da.json"
  - "apps/web/src/features/calendar/events/EventRsvpSection.tsx"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarRsvpScopeParam.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/rsvpCalendarEventRequest.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/rsvpCalendarEventRequestRecurrenceId.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/rsvpCalendarEventRequestScope.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/macro_db_client/migrations/20260810154320_calendar_override_attendees.sql"
  - "packages/sdk/generated/email/index.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
severity: user-facing
source: backfilled
---

# fix(calendar): preserve per-occurrence RSVP state and scope event responses

[#5533](https://github.com/macro-inc/macro/pull/5533), merged 2026-08-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Google records an instance-scoped RSVP — including OOO auto-declines — on exception instances, never on the series master; overrides had no attendee model and were write-only, so those responses were dropped and every occurrence showed the series answer. This stores exception attendee lists per occurrence, resolves them in the occurrence projection with fallback to the series list, and scopes the RSVP mutation to this-event (default) or the whole series behind a picker for recurring events.

Tradeoffs: no this-and-following scope — the provider API has no range field on exceptions, so a forward response would have to be emulated by enumerating instances and would silently expire past the synced window (tracked separately); this-event RSVPs resolve the instance id via /instances (one extra GET) instead of constructing it, since instance id formats aren't a contract.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/tests/mutations.test.tsx`

## Prior art

_not recorded_
