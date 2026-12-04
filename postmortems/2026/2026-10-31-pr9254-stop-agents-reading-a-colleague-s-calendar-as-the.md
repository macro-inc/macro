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
source: backfilled
---

# fix(calendar): stop agents reading a colleague's calendar as the user's

[#9254](https://github.com/macro-inc/macro/pull/9254), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

An agent reading a calendar could not tell whose it was. An inbox syncs every calendar its account can see under its own address, so a colleague's calendar shared with the user reports the user's address as `inbox`. Occurrences named nothing else, and `role` called the user the organizer of anything on a calendar they can write. The agent took a colleague's all-day trip for the user's own location, asked about the wrong time zone, and ran a conflict check against someone else's meetings.

Measured with the in-app agent on a fixture holding a colleague's calendar, three prompts at five runs each, same model before and after:

| Failure | Before | After |
| --- | --- | --- |
| Tells the user they will be at the colleague's destination | 3/5, plus 1 hedged | 0/5 |
| Plans the user's week around the colleague's trip | 1/5 | 0/5 |
| Counts a colleague's or team calendar's event as the user's conflict | 3/5, plus 1 hedged | 0/5, plus 1 hedged |

## Fix

No provider field says whose a calendar is, so the guidance is worded for what the data supports:

| Signal | Why it cannot say whose it is |
| --- | --- |
| `inbox` | The syncing account, the same on every calendar of that account |
| Provider access role | Google gives `owner` to anyone with manage rights, on a colleague's primary calendar too; Outlook stores only `canEdit` |
| `isPrimary` | False on a person's own other calendars |
| `viewerCan.organize` | Writing a calendar grants it |

`contributesToAvailability` is the nearest thing: the user's own setting, by default the primaries of inboxes they own. Team availability already treats it, with meetings the user attends, as their schedule ("Subscribed coworkers' events do not block a person's time unless they attend or included that calendar"), so the agent now uses the same rule. Anything else is named by its calendar and is not the user's location or busy time. The calendar's name is what says whose it is, since Google names a person's primary calendar after them or their address.

```
occurrence row    { inbox, role }  ->  { calendarName, contributesToAvailability, inbox, role }
                                        |             |                         |      |
                                        |             |                         |      organizer only with evidence
                                        |             |                         unchanged, for the copy rules
                                        |             what counts as the user's schedule
                                        what to call it, and often whose it is
```

Code mode now gives an agent each method's signature and the first sentence of its doc per turn, and agents read `occurrences` with `ReadCodeDocs` but rarely the class. So the rule opens the `occurrences()` doc, and the new fields surface through the signature.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/calendar/namespace.test.ts`

## Prior art

_not recorded_
