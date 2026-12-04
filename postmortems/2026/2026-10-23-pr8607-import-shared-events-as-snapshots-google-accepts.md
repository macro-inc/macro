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
source: enriched
---

# fix(calendar): import shared events as snapshots Google accepts

[#8607](https://github.com/macro-inc/macro/pull/8607), merged 2026-10-23.

## Symptom

A channel member who was neither organizer nor attendee could get HTTP 409 when adding a shared event to their calendar.

## Root cause

The Google event import sent the original organizer with no attendees, so it did not identify the destination calendar as a participant.

## Fix

`calendar_events` imports a private snapshot containing the destination calendar as its sole accepted attendee. Sync persists the snapshot marker, and capabilities and `EventRsvpSection.tsx` suppress meeting mutations and RSVP for the copy.

## How it was found

A development request to the event-copy endpoint returned `participantIsNeitherOrganizerNorAttendee`.

## Prevention

The `crates/calendar_events/src/domain/mutations/test/copy.rs`, `src/domain/capabilities/test.rs`, `src/outbound/google/test/import.rs`, and `src/outbound/pg/test.rs` suites cover snapshot import, capabilities, and persistence. The web `EventRsvpSection.test.tsx` and `SharedEventActions.test.tsx` cover the resulting UI.

## Prior art

- [#8558](https://github.com/macro-inc/macro/pull/8558): Added the shared-event import path.
