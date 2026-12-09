---
pr: 8655
title: "fix(calendar): refuse Add to calendar while a join request is open"
date: 2026-10-23
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx"
  - "apps/web/src/features/calendar-view/components/SharedEventActions.tsx"
  - "apps/web/src/lib/queries/calendar/copy.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarMutationErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations/copy.rs"
  - "crates/calendar_events/src/domain/mutations/test/copy.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/outbound/calendar_service_mutations.rs"
  - "crates/calendar_events/src/outbound/calendar_service_mutations/test.rs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "crates/graphql_calendar/src/mutation/test.rs"
  - "docs/agent-guide/calendar.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CalendarMutationErrorCode.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CopyCalendarEventErrors.md"
  - "packages/sdk-docs/reference/src/entities/calendar/event/classes/CalendarEvent.md"
  - "packages/sdk/generated/calendar/sdk.gen.ts"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/src/entities/calendar/event.ts"
severity: user-facing
source: enriched
---

# fix(calendar): refuse Add to calendar while a join request is open

[#8655](https://github.com/macro-inc/macro/pull/8655), merged 2026-10-23.

## Symptom

A user with an open request to join a shared calendar event could still import a snapshot through an API or tool. A later invitation could merge into that snapshot.

## Root cause

The shared-event card hid its copy control, but `copy_shared_event` did not check join-request status.

## Fix

The mutation in `copy.rs` rejects pending or accepted requests with `JoinRequestOpen` before the provider call. The HTTP and GraphQL adapters propagate the typed error, and `SharedEventActions.tsx` explains the state to the user.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/domain/mutations/test/copy.rs`, `crates/graphql_calendar/src/mutation/test.rs`, and `apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx` cover refusal and error handling.

## Prior art

- [#8635](https://github.com/macro-inc/macro/pull/8635): Hid the card's copy control for the same join-request states.
