---
pr: 14419
title: "fix(calendar): find events by a guest's or organizer's name and address"
date: 2026-12-06
area: "calendar"
crates:
  - "docs"
  - "infra"
  - "macro_db_client"
  - "opensearch_client"
  - "opensearch_query_builder"
  - "search_processing_service"
  - "web"
paths:
  - ".sqlx/query-1512347c07f3786defc77977aedb9056660b549384b4dd1a44fe7771d1c40aa6.json"
  - "apps/docs/product/calendar.mdx"
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/calendar-view/browser-test/header/fixture-state.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/fixture.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/soup-search.ts"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "crates/clients/vendors/opensearch_client/AGENTS.md"
  - "crates/clients/vendors/opensearch_client/src/search/calendar_events.rs"
  - "crates/clients/vendors/opensearch_client/src/search/calendar_events/test.rs"
  - "crates/clients/vendors/opensearch_client/src/search/model.rs"
  - "crates/clients/vendors/opensearch_client/src/search/query.rs"
  - "crates/clients/vendors/opensearch_client/src/search/unified.rs"
  - "crates/clients/vendors/opensearch_client/src/search/unified/test.rs"
  - "crates/clients/vendors/opensearch_client/src/upsert/calendar_event.rs"
  - "crates/clients/vendors/opensearch_client/src/upsert/test.rs"
  - "crates/clients/vendors/opensearch_client/tests/content_search/calendar_organizers.rs"
  - "crates/clients/vendors/opensearch_client/tests/content_search/calendar_people.rs"
  - "crates/clients/vendors/opensearch_client/tests/content_search/entity_kinds.rs"
  - "crates/clients/vendors/opensearch_client/tests/content_search/main.rs"
  - "crates/clients/vendors/opensearch_query_builder/src/request/highlight.rs"
  - "crates/macro_db/macro_db_client/src/calendar_event/get_event_for_index.rs"
  - "crates/macro_db/macro_db_client/src/calendar_event/get_event_for_index/test.rs"
  - "docs/agent-guide/calendar.md"
  - "infra/stacks/opensearch/helpers/README.md"
  - "infra/stacks/opensearch/helpers/scripts/add_calendar_people_names.test.ts"
  - "infra/stacks/opensearch/helpers/scripts/add_calendar_people_names.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
  - "services/search_processing_service/src/process/calendar_event.rs"
severity: user-facing
source: written
---

# fix(calendar): find events by a guest's or organizer's name and address

[#14419](https://github.com/macro-inc/macro/pull/14419), merged 2026-12-06.

## Symptom

Typing a person's first name into the calendar's search box showed "No
matching events", though that person organized or was a guest on many of the
user's events.

## Root cause

The calendar index held no names of the people on an event: the organizer,
creator and guest addresses were lowercased keyword fields that only the
people operators filter on. Calendar search matched typed words against the
title fields alone, so a name or an address never matched.

## Fix

The indexer gathers every name an event's organizer and guests go by (the
invitation, the event inbox's contacts, Macro profiles) into two text fields.
Each typed word now matches a title, one of those names, or the start of the
organizer's or a guest's address, never a bare domain. The calendar search box
names the person a result was found by, the word marked, and Search rows carry
the same person as their match. Events indexed before need the mapping script
and the calendar events backfill.

## How it was found

A user report in calendar feedback.

## Prevention

`tests/content_search/calendar_people.rs` runs first names, full names,
addresses, address starts, domains and name-plus-title searches against a real
index; 11 of its 14 cases fail on the old builder. The indexer test covers
every name source for organizers and guests, and the calendar header browser
suite checks the person shown on a result.

## Prior art

- #13201 added the organizer fields to the calendar index for `from:`, in the
  same files, but not for typed words.
- #9378 found conversations by participant names: match each typed word on its
  own, which this follows.
- #8435 gathered people from one source only: names here come from the
  invitation, the inbox and profiles independently.
- #8036 preferred each item's own provider name over a shared one; the
  invitation's names are kept alongside contact names.
- #11525 missed contacts outside a bounded local list; this matches on the
  server index instead.
- #9264 put calendar metadata on search rows.
