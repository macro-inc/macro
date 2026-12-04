---
pr: 8607
title: "fix(calendar): import shared events as snapshots Google accepts"
date: 2026-10-23
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "complete_graph"
  - "email_api_client"
  - "graphql_calendar"
  - "macro_db_client"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".sqlx/query-016f7113ff9ca747db34371da7ebae5015ca5ebcb0d33fa4495dfa55f7966eee.json"
  - ".sqlx/query-0d7efeee57278157306e5c967d0f3632cad11024cf298236c74d14acef1c3413.json"
  - ".sqlx/query-42c1caf50626b8a2991495101488cc07f27e1fea8dbecd89281355bc65ebd5be.json"
  - ".sqlx/query-5852d061b733bb2b75db5411984320a814d82851e28e3b7e88be0fdd32a3bcc1.json"
  - ".sqlx/query-ba2831f014bc1c20230c4fcfbe6fb3ae3f0a92d9d558f96b7143bb2e50f18051.json"
  - ".sqlx/query-d6628ccd51d8ea650b8236fde30efc7ded53259dc388232b83a12150cdf7b819.json"
  - "apps/web/src/features/calendar-view/components/EventRsvpSection.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventRsvpSection.tsx"
  - "apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx"
  - "apps/web/src/features/calendar-view/components/SharedEventActions.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-ui-flag.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/queries/calendar/copy.ts"
  - "apps/web/src/lib/queries/calendar/graphql/map.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/fixtures.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarMutationErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarEvent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/calendar.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/capabilities/test.rs"
  - "crates/calendar_events/src/domain/changes/test.rs"
  - "crates/calendar_events/src/domain/meeting_links/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/models/test.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/copy.rs"
  - "crates/calendar_events/src/domain/mutations/details.rs"
  - "crates/calendar_events/src/domain/mutations/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/copy.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/providers.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/domain/team_availability/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/outbound/calendar_service_mutations.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/import.rs"
  - "crates/calendar_events/src/outbound/google/test/import.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/changes.rs"
  - "crates/calendar_events/src/outbound/pg/invitations.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/complete_graph/src/schema/test/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/normalize.rs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "crates/graphql_calendar/src/objects.rs"
  - "crates/graphql_calendar/src/test_fixtures.rs"
  - "crates/macro_db_client/migrations/20261022230315_calendar_event_snapshot.sql"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CalendarEvent.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CalendarMutationErrorCode.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CopyCalendarEventErrors.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/InviteCalendarEventGuestsErrors.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/RsvpCalendarEventErrors.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/UpdateCalendarEventErrors.md"
  - "packages/sdk-docs/reference/generated/email/types.gen/type-aliases/CalendarEvent.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/CalendarEvent.md"
  - "packages/sdk-docs/reference/src/entities/calendar/event/classes/CalendarEvent.md"
  - "packages/sdk/generated/calendar/sdk.gen.ts"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/calendar/event.test.ts"
  - "packages/sdk/src/entities/calendar/event.ts"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(calendar): import shared events as snapshots Google accepts

[#8607](https://github.com/macro-inc/macro/pull/8607), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Add to calendar on a channel-shared event failed on dev for exactly the people it is offered to. Peter, a channel member who is not on the meeting, got:

```
POST /calendar/events/{id}/copy
409 provider_rejected: The owner of the calendar must either be the organizer or an attendee of an event that is imported. (reasons: participantIsNeitherOrganizerNorAttendee)
```

Google's `events.import` only takes an event into the calendar of its organizer or one of its attendees. The import body from #8558 sent the meeting's organizer and deliberately no attendees, so every import by a non-attendee was refused. #8558's tests stubbed the provider, so no real import ran before it merged.

## Fix

The copy is now a snapshot: the real organizer stays, and the target calendar is listed as the only guest, already accepted, so Google accepts the import while the meeting's guest list and join link still stay out. A private extended property marks it as Macro's snapshot, and sync stores that as `is_snapshot`.

```
import body                                   Macro after sync
-----------                                   ----------------
iCalUID   = meeting UID                       is_snapshot = true
organizer = real organizer                    viewerCan   = nothing
attendees = [calendar, accepted]              RSVP / invite -> 403 snapshot
extendedProperties.private.macroSnapshot      details -> 403 guests_cannot_modify
(no other guests, no conference)              delete, reminders -> allowed
```

Listing the viewer as a guest would otherwise make Macro treat the snapshot as a real invitation: RSVP buttons whose answers never reach the organizer, and Add guests on a private copy. A snapshot therefore grants no capability, and the server refuses answers and invitations on it with a typed `snapshot` error. Its owner may change only what a guest without modify rights may (reminders and availability, through #8557's rule), and may delete it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/EventRsvpSection.test.tsx`
- `apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx`
- `apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.test.tsx`
- `apps/web/src/features/calendar/types.test.ts`
- `apps/web/src/features/calendar/utils/event-guest-editing.test.ts`
- `apps/web/src/features/email-thread/calendar-invitation.test.tsx`
- `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/fixtures.ts`
- `crates/graphql_calendar/src/test_fixtures.rs`
- `packages/sdk/src/entities/calendar/event.test.ts`

## Prior art

_not recorded_
