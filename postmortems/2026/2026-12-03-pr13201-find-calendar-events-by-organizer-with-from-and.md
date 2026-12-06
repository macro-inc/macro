---
pr: 13201
title: "fix(search): find calendar events by organizer with from: and author:"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "opensearch_client"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "crates/opensearch_client/src/search/calendar_events.rs"
  - "crates/opensearch_client/src/search/calendar_events/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/upsert/calendar_event.rs"
  - "crates/opensearch_client/src/upsert/test.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/domain/operator_names.rs"
  - "crates/search_service/src/domain/operator_names/test.rs"
  - "crates/search_service/src/outbound/operator_names.rs"
  - "crates/search_service/src/outbound/operator_names/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): find calendar events by organizer with from: and author:

[#13201](https://github.com/macro-inc/macro/pull/13201), merged 2026-12-03.

## Symptom

Calendar searches with `from:` or `author:` could return no events and present the operators as plain text.

## Root cause

The operator kind rules excluded calendar events, so those terms did not become organizer filters.

## Fix

Include calendar in the operator parser and highlighting. Resolve organizers for the backend query and index organizer fields for calendar event matching.

## How it was found

Development queries with calendar type and organizer terms returned no results despite events being in scope.

## Prevention

Update operator parsing and highlighting tests and calendar query coverage in `opensearch_client/src/search/calendar_events/test.rs` and `search_service/src/api/search/search_operators/test.rs`.

## Prior art

None found.
