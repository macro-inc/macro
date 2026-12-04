---
pr: 13260
title: "fix(search): from:me finds events you made on a shared Google calendar"
date: 2026-12-03
area: "search"
crates:
  - "calendar_events"
  - "docs"
  - "macro_db_client"
  - "opensearch_client"
  - "search_processing_service"
  - "search_service"
paths:
  - ".sqlx/query-013757735639a7ec3f9d208d43d4b47fe79b281a1d8df0b03fd54ebdc5526d6a.json"
  - "apps/docs/product/search.mdx"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/acting.rs"
  - "crates/calendar_events/src/domain/acting/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/macro_db_client/src/calendar_event/get_event_for_index.rs"
  - "crates/opensearch_client/src/search/calendar_events.rs"
  - "crates/opensearch_client/src/search/calendar_events/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/upsert/calendar_event.rs"
  - "crates/opensearch_client/src/upsert/test.rs"
  - "crates/opensearch_client/tests/content_search/calendar_organizers.rs"
  - "crates/opensearch_client/tests/content_search/entity_kinds.rs"
  - "crates/opensearch_client/tests/content_search/main.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/domain/operator_names.rs"
  - "crates/search_service/src/domain/operator_names/test.rs"
  - "crates/search_service/src/outbound/operator_names.rs"
  - "crates/search_service/src/outbound/operator_names/test.rs"
  - "docs/agent-guide/search.md"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
  - "services/search_processing_service/src/process/calendar_event.rs"
severity: user-facing
source: backfilled
---

# fix(search): from:me finds events you made on a shared Google calendar

[#13260](https://github.com/macro-inc/macro/pull/13260), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Google names the calendar an event was made on as that event's organizer. An event made on a shared (group) Google calendar has the calendar's id (`…@group.calendar.google.com`) as its organizer, not the address of the person who made it. `type:meeting from:me` and `author:me type:event` matched only the addresses of the caller's own inboxes, so they missed every event the caller made on such a calendar.

Counting every calendar the caller can write as theirs is too wide. A team calendar is written by everyone on the team, and Google makes everyone who can edit a calendar its owner, so no access role tells a team calendar from the caller's own. A colleague's primary calendar shared with edit rights is worse: its id is the colleague's address, so their whole schedule would read as the caller's.

## Fix

An organizer `me` on a calendar event now matches either:

- an event whose organizer is one of the caller's own inbox addresses, as before, or
- an event whose organizer is a Google group calendar one of those inboxes can write, **and** whose creator (Google's `creator.email`, stored as `calendar_events.creator_email`) is one of those addresses.

A person's address never counts as the caller's: a colleague's primary calendar shared as writer or owner adds nothing, and neither does a colleague's event on a team calendar.

```
type:meeting from:me
  operator names      me -> CalendarEventLabelReader::own_organizers
                            addresses:        each own inbox's address
                            group_calendars:  writable calendars whose id is
                                              …@group.calendar.google.com
  calendar filter     organizer_email in addresses
                      OR (organizer_email in group_calendars
                          AND creator_email in addresses)
```

The group-calendar half applies only while every organizer operator in the search names `me` (`own_organizer_calendars`). `from:me OR from:ana` is one operator, so it finds everything `from:me` finds plus Ana's events. `from:me author:<address>` is two operators that must both hold, so only that address counts. These rules from #13201 still hold:

- Delegated inboxes don't count.
- A typed address stands only for itself.
- `inbox:` keeps its own read of the inboxes the caller can read.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/calendar_organizers.rs`
- `crates/opensearch_client/tests/content_search/entity_kinds.rs`
- `crates/opensearch_client/tests/content_search/main.rs`

## Prior art

_not recorded_
