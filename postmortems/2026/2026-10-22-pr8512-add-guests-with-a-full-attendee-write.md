---
pr: 8512
title: "fix(calendar): add guests with a full attendee write"
date: 2026-10-22
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "code_execution"
  - "docs"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".sqlx/query-c40a9affafd72a22fa8355861c232f7b1b0310fe3cfb9627b5391c4ce117b4a2.json"
  - ".sqlx/query-d701c5c7fde5479f2b11f3f8341bfe6f74f394db3181bc5f0a8a8172d498d52d.json"
  - "apps/docs/AI/mcp/tools/update-calendar-event.mdx"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarMutationErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/capabilities/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/models/test.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/invite.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/update_calendar_event.rs"
  - "crates/calendar_events/src/outbound/calendar_service_mutations.rs"
  - "crates/calendar_events/src/outbound/calendar_service_mutations/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "crates/graphql_calendar/src/mutation/test.rs"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CalendarEvent.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CalendarMutationErrorCode.md"
  - "packages/sdk-docs/reference/generated/email/types.gen/type-aliases/CalendarEvent.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/CalendarEvent.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/calendar/event.test.ts"
  - "packages/sdk/src/entities/calendar/event.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): add guests with a full attendee write

[#8512](https://github.com/macro-inc/macro/pull/8512), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The dev check of the guest invite route failed: `POST /calendar/events/{id}/guests` (organizer, one new guest, scope all) answered `409 provider_rejected` with Google's `omittedAttendeesSpecified` ("The request specified attendees that should have been omitted"). Google's `attendeesOmitted` mode only updates attendees already on the event, so the partial patch #8491 shipped cannot add anyone. The same check showed the create response returning `guestPolicy: null`, while GraphQL and the UI treat it as always present.

## Fix

The invite still reads the event first, then writes the whole list instead of a partial one:

```
read the event (or the occurrence's instance)
  gone                                   -> NotFound
  actor neither organizes nor attends    -> NotAttendee
  actor is a guest:
    live policy lets guests neither modify nor invite -> GuestsCannotInvite (+ store that policy)
    live policy hides the guest list                  -> GuestListHidden    (+ store that policy)
drop guests Google already lists; nothing new -> refresh only
PATCH { attendees: [every attendee Google returned, unchanged] + [new guests] } ?sendUpdates=all
  403 -> GuestsCannotInvite (+ store invite/modify off)
refresh the series and persist the echo
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx`
- `apps/web/src/features/calendar/types.test.ts`
- `apps/web/src/features/email-thread/calendar-invitation.test.tsx`
- `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts`
- `packages/sdk/src/entities/calendar/event.test.ts`

## Prior art

_not recorded_
