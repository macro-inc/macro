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
source: backfilled
---

# fix(calendar): refuse Add to calendar while a join request is open

[#8655](https://github.com/macro-inc/macro/pull/8655), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

#8635 hides Add to calendar on a shared-event card once the viewer has asked to join, because the sharer's answer is an invitation to the meeting under its own iCalendar UID and a snapshot added meanwhile takes that invitation in. Only the button was hidden. `POST /calendar/events/{id}/copy`, the SDK's `addToCalendar` and the agent's code-mode `copyCalendarEvent` still imported a snapshot, so a later acceptance folded into it.

## Fix

- `copy_shared_event` now refuses with a typed `join_request_open` error (HTTP 409) while the requester's request to join that event is pending or accepted. It refuses exactly where #8635 hides the button. A declined request still allows a copy, as on the card. The check runs after the already-on-calendar rule and before anything reaches Google.
- The error is mapped on every path: the REST error code, the calendar-service HTTP client that `email` and the agents use, GraphQL's `code` extension, and the agent tool's description. The agent's text says the user asked to join, that the event arrives as the organizer's invitation, and that a copy can be added only if the request is declined.
- Web: the card's copy mutation recognizes the code and shows "You've asked to join this event" with "It reaches your calendar once you're added as a guest." The mention preview is already invalidated when the mutation settles, so a stale card refreshes to Requested or Invited and drops the button.
- The `calendar.copy_shared_event` span records the outcome `join_request_open`, on the server and in the browser.
- Docs: the route's OpenAPI description and its 409 response, the SDK's `addToCalendar` comment, `crates/calendar_events/AGENTS.md`, and the calendar agent guide. The generated specs, web types, SDK clients, sdk-docs and code-mode bundle are regenerated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx`

## Prior art

_not recorded_
