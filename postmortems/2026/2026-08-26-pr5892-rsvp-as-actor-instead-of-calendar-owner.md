---
pr: 5892
title: "fix(calendar): rsvp as actor instead of calendar owner"
date: 2026-08-26
area: "calendar"
crates:
  - "calendar_events"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-4bc9261979cc9d7efd0c2caa7a09cbb0748f5386de237ae04df72e73e594995a.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/acting.rs"
  - "crates/calendar_events/src/domain/acting/test.rs"
  - "crates/calendar_events/src/domain/mod.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(calendar): rsvp as actor instead of calendar owner

[#5892](https://github.com/macro-inc/macro/pull/5892), merged 2026-08-26.

## Symptom

RSVP through a delegated calendar could update the calendar owner's attendee row. More than one guest could appear as “you.”

## Root cause

The calendar domain derived actor identity from all visible calendars, mixing the user's own addresses with delegated ones.

## Fix

Separate the target's token identity from `ActorInboxes`, built only from owned inboxes. Use actor addresses for attendee matching and response labels, and return `NotAttendee` before a provider call when no actor can be matched.

## How it was found

_not recorded_

## Prevention

Add actor construction, delegated RSVP, and creation target tests across `crates/calendar_events/src/domain/` and the Google and Postgres adapter test modules.

## Prior art

- [#5891](https://github.com/macro-inc/macro/pull/5891): Established organizer-as-guest creation behavior that this change preserves.
- [#5533](https://github.com/macro-inc/macro/pull/5533): Earlier fix to scope calendar RSVP and event responses.
