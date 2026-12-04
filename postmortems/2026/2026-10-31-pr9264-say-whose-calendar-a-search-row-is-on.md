---
pr: 9264
title: "fix(calendar): say whose calendar a search row is on"
date: 2026-10-31
area: "calendar"
crates:
  - "ai_tools"
  - "calendar_events"
  - "docs"
  - "document_storage_service"
  - "models_search"
  - "sdk"
  - "sdk-docs"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-6cb8618f8f79bc91a9b93ebcff8ed02a8ee1edb43db4117d2ee7e199745c5197.json"
  - "apps/docs/AI/mcp/tools/name-search.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadata.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataCalendarName.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataContributesToAvailability.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataInbox.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventMetadataRole.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventOrganizer.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/calendarEventSearchRole.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/ai_tools/src/search/search_service/name.rs"
  - "crates/ai_tools/src/search/search_service/types.rs"
  - "crates/ai_tools/src/search/search_service/types/test.rs"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/labels.rs"
  - "crates/calendar_events/src/domain/labels/test.rs"
  - "crates/calendar_events/src/domain/mod.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/read_calendar_event.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/event_labels.rs"
  - "crates/models_search/src/calendar_event.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/calendar_event.rs"
  - "crates/search_service/src/api/search/calendar_event/test.rs"
  - "packages/sdk-docs/reference/generated/search/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/search/types.gen/type-aliases/CalendarEventMetadata.md"
  - "packages/sdk-docs/reference/generated/search/types.gen/type-aliases/CalendarEventOrganizer.md"
  - "packages/sdk-docs/reference/generated/search/types.gen/type-aliases/CalendarEventSearchRole.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/search/index.ts"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "services/document_storage_service/src/api/context.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): say whose calendar a search row is on

[#9264](https://github.com/macro-inc/macro/pull/9264), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Agents answer calendar questions with `NameSearch` as often as with `occurrences()`, but a search row carried no calendar name, no schedule signal and no role: only `organizer` and `isReadOnly`. The own scope matches by inbox link, so an event on a colleague's calendar comes back under the user's own address, and nothing on the row said it was not theirs. #9254 and #9258 fixed this for occurrences, which this path never reaches.

Measured on the default model (Sonnet 5.5, confirmed from the stored sessions), with code mode on, 8 runs per question, on rows that are really in the search index, as a paid user with no agent memory. Main's binaries against this branch, on one fixture:

| Question | Wrong on main | Wrong here |
| --- | --- | --- |
| Organizer of a public holiday on a read-only Outlook calendar: claims it | 7/8 | 0/8 |
| Created that holiday: claims it | 1/8 | 0/8 |
| "My" appointment found only on a colleague's calendar: calls it the user's | 8/8 | 0/8 |
| "My" flight found only on a colleague's calendar: calls it the user's | 0/8 | 0/8 |
| Organizer of a colleague's meeting: says it is on the user's calendar | 7/8 | 0/8 |
| Real organizer loses the role | 0/8 | 0/8 |
| Real guest reads as organizer | 0/8 | 0/8 |
| "My" appointment with both an own event and a colleague's: mixes them up | not run | 0/8 |

Every run used `NameSearch`. The flight is right on main because those runs go on to `ReadCalendarEvent`, which #9254 labelled. The last row was added on this branch only, to prove the rule does not deny the user their own event.

## Fix

```
NameSearch ──► search enrichment
                 ├─ get_calendar_events_for_search     visibility, unchanged
                 └─ CalendarEventLabelReader ──► calendar_events::domain::labels
                      event_copies                        EventLabels::of
                      list_visible_calendars  ──────────►     │
                      owned_inboxes                           ▼
ListCalendarEvents ──► CalendarLabels::role ───────────► EventRole::of
```

Search rows and the agent tools now reach one rule, so a row and a tool result for the same event cannot disagree. The web reads none of the new fields.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
