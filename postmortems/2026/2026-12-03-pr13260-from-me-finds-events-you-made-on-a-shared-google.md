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
source: enriched
---

# fix(search): from:me finds events you made on a shared Google calendar

[#13260](https://github.com/macro-inc/macro/pull/13260), merged 2026-12-03.

## Symptom

Calendar searches for events organized by the current user missed events they created on shared calendars.

## Root cause

The operator matched only the user's inbox addresses against the organizer. On shared calendars, the organizer identity is the calendar itself.

## Fix

Also match events on writable group calendars when the event creator belongs to the caller's inbox addresses. Keep the existing direct organizer match.

## How it was found

_not recorded_

## Prevention

Expanded organizer coverage in `opensearch_client/tests/content_search/calendar_organizers.rs` and `search_service/src/domain/operator_names/test.rs`.

## Prior art

- [#13201](https://github.com/macro-inc/macro/pull/13201): Added the calendar organizer operators extended here.
