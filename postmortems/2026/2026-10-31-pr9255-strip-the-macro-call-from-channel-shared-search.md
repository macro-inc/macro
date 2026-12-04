---
pr: 9255
title: "fix(calendar): strip the Macro call from channel-shared search rows"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
  - "search_service"
paths:
  - ".sqlx/query-300fac63e0381a1cec1e2f171ac872c39a081468a1e77b91e547ce0e10d75fb0.json"
  - ".sqlx/query-e37f4ad26cedd8187256b56fe295ccb90bee8396e070a7c535b8a6350c539a3d.json"
  - "Cargo.lock"
  - "crates/calendar_events/AGENTS.md"
  - "crates/macro_db_client/src/calendar_event/get_events_for_search.rs"
  - "crates/macro_db_client/src/calendar_event/get_events_for_search/test.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/Cargo.toml"
  - "crates/search_service/src/api/search/calendar_event.rs"
  - "crates/search_service/src/api/search/calendar_event/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): strip the Macro call from channel-shared search rows

[#9255](https://github.com/macro-inc/macro/pull/9255), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

A channel share carries no join link, but search enrichment withheld only `conference_url`. A Macro call's link travels in the event's description, which enrichment returned as stored, so `POST /dss/search` handed the join link to channel members who were never invited. #9249 closed the same leak in the mention preview.

## Fix

```
get_calendar_events_for_search      row + holds_meeting (decided in SQL)
        |
construct_search_result
        |-- holds_meeting  -> description as stored
        `-- otherwise      -> content_without_macro_call(description)
```

A viewer holds the meeting when the row is on their calendars, or a live, non-snapshot copy of it is, owned or through a delegated inbox. Copies pair by `calendar_meeting_uid`, as the mention preview pairs them.

Enrichment is the gate because it is the only one every path crosses: an id named in the `own` scope reaches a shared row too, and the web's single-entity refetch sends exactly that, so scoping the search would not have closed this.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
