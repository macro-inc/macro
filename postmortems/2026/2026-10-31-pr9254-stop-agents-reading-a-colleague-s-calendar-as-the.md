---
pr: 9254
title: "fix(calendar): stop agents reading a colleague's calendar as the user's"
date: 2026-10-31
area: "calendar"
crates:
  - "agent_code_mode"
  - "calendar_events"
  - "code_execution"
  - "complete_graph"
  - "docs"
  - "graphql_calendar"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".sqlx/query-2931b867108ca0c4ec762b5c6a63234c42fd729bf72f4fc608db50ebacc8770d.json"
  - ".sqlx/query-2dd649f2563bc69fcc95f287ba37ec0126d111926966e0ce09ce9d832ca42161.json"
  - ".sqlx/query-305988961f4db0ae26c829c3a4185362f1134300cefe919efb569397271b61a6.json"
  - ".sqlx/query-fcf823f6c8653f971effeb18f04453a9158c71937ee6bcb77f45c7eba0b1f38b.json"
  - "apps/docs/AI/mcp/tools/list-calendar-events.mdx"
  - "apps/docs/AI/mcp/tools/list-calendars.mdx"
  - "apps/docs/AI/mcp/tools/read-calendar-event.mdx"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/calendarMentionEvent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/visibleCalendar.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarMentionEvent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/changes/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations/test/join.rs"
  - "crates/calendar_events/src/inbound/axum_router/test.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/list_calendar_events.rs"
  - "crates/calendar_events/src/inbound/toolset/list_calendars.rs"
  - "crates/calendar_events/src/inbound/toolset/read_calendar_event.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/inbound/toolset/test/read_calendar_event.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/changes.rs"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/calendar_events/src/outbound/pg/test/team_sharing.rs"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "crates/complete_graph/src/schema/test/calendar.rs"
  - "crates/graphql_calendar/src/objects/test.rs"
  - "crates/graphql_calendar/src/user_query/test.rs"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/CalendarMentionEvent.md"
  - "packages/sdk-docs/reference/generated/calendar/types.gen/type-aliases/VisibleCalendar.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/CalendarMentionEvent.md"
  - "packages/sdk-docs/reference/src/entities/calendar/calendar/classes/Calendar.md"
  - "packages/sdk-docs/reference/src/entities/calendar/namespace/classes/CalendarNamespace.md"
  - "packages/sdk-docs/reference/src/entities/calendar/namespace/type-aliases/CalendarEventRole.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/calendar/calendar.ts"
  - "packages/sdk/src/entities/calendar/namespace.test.ts"
  - "packages/sdk/src/entities/calendar/namespace.ts"
severity: user-facing
source: enriched
---

# fix(calendar): stop agents reading a colleague's calendar as the user's

[#9254](https://github.com/macro-inc/macro/pull/9254), merged 2026-10-31.

## Symptom

Calendar agents could describe a colleague's event as the user's own travel or count it as their scheduling conflict.

## Root cause

Occurrence data exposed the syncing inbox without the calendar name or its availability contribution. Access roles described permissions that did not identify whose schedule the event belonged to.

## Fix

Expose the calendar name and `contributesToAvailability` through visible calendars and occurrence output. Guide calendar tools and SDK consumers to distinguish visible events from the user's schedule or events they attend.

## How it was found

Repeated agent prompts on a shared-calendar fixture reproduced the incorrect location and conflict claims.

## Prevention

Extend calendar tool tests in `crates/calendar_events/src/inbound/toolset/test.rs` and `test/read_calendar_event.rs`, repository sharing tests, and `packages/sdk/src/entities/calendar/namespace.test.ts`.

## Prior art

None found.
