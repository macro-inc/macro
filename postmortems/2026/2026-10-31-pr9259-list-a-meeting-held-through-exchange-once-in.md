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
source: backfilled
---

# fix(calendar): list a meeting held through Exchange once in search

[#9259](https://github.com/macro-inc/macro/pull/9259), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The shared calendar search scope left out meetings the caller holds by comparing raw iCalendar UIDs, so a channel member whose copy has an Exchange-wrapped UID got the meeting in both scopes, as two rows of the mention menu; it now pairs copies by `calendar_meeting_uid`, as the mention preview and `holds_meeting` do, and the anti-join stays an index probe on `calendar_events_meeting_uid_idx`.

This exclusion deliberately differs from `holds_meeting` on a snapshot: it asks which row to list, not who may read the join link, and a snapshot is a row of the caller's own scope, so it counts as held here though it is not a seat. A cancelled copy counts in neither, because it no longer previews and the share is then the only row that opens.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
