---
pr: 8861
title: "fix(calendar): say a meeting already on the user's calendar can't go on another"
date: 2026-10-26
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "docs"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/add-shared-calendar-event.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/add_shared_calendar_event.rs"
  - "crates/graphql_calendar/src/mutation.rs"
  - "packages/sdk-docs/reference/src/entities/calendar/event/classes/CalendarEvent.md"
  - "packages/sdk-docs/reference/src/entities/calendar/namespace/classes/CalendarNamespace.md"
  - "packages/sdk-docs/reference/src/entities/email/thread/classes/EmailThread.md"
  - "packages/sdk/src/entities/calendar/event.ts"
  - "packages/sdk/src/entities/calendar/namespace.ts"
  - "packages/sdk/src/entities/email/thread.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): say a meeting already on the user's calendar can't go on another

[#8861](https://github.com/macro-inc/macro/pull/8861), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When AddSharedCalendarEvent refused a duplicate with "This event is already on one of the user's calendars", the agent offered to add the meeting to another of the user's calendars instead. The server refuses a copy on every calendar while the user holds the meeting, so that offer can never succeed. The refusal now says so: the MCP tool's message, the 409 text REST and GraphQL return to code-mode agents, the tool description, and the SDK docs for `addToCalendar` and the email thread's `addEventToCalendar`. The rule is also on the `CalendarNamespace` page, since code mode sends only that page when the calendar section is over its budget. The SDK reference, the code-mode documentation, the web tool types and the MCP tool page are regenerated. The web matches the `already_on_calendar` code, not the text, so its toasts are unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
