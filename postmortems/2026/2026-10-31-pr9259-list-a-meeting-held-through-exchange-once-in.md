---
pr: 9259
title: "fix(calendar): list a meeting held through Exchange once in search"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "search_service"
paths:
  - ".sqlx/query-7400849a711418e11e6f7ee24ad84446bc71a0e0cfe5d6b379e191d1be1f831e.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/macro_db_client/src/calendar_event/get_events_for_search.rs"
  - "crates/macro_db_client/src/calendar_event/get_events_for_search/test.rs"
  - "crates/search_service/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(calendar): list a meeting held through Exchange once in search

[#9259](https://github.com/macro-inc/macro/pull/9259), merged 2026-10-31.

## Symptom

A meeting could appear twice in the calendar mention menu if the viewer held an
Exchange-wrapped copy and also received a channel share.

## Root cause

The shared calendar search exclusion compared raw iCalendar UIDs, which differ between
provider copies of the same meeting.

## Fix

`crates/macro_db_client/src/calendar_event/get_events_for_search.rs` compares the
normalized `calendar_meeting_uid` through the existing index. A usable snapshot counts
as a held row, and a cancelled copy does not suppress the shared result.

## How it was found

_not recorded_

## Prevention

`crates/macro_db_client/src/calendar_event/get_events_for_search/test.rs` tests
excluding a shared meeting held under a wrapped UID.

## Prior art

None found.
