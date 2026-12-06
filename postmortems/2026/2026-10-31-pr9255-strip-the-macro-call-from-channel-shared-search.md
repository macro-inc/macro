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
source: enriched
---

# fix(calendar): strip the Macro call from channel-shared search rows

[#9255](https://github.com/macro-inc/macro/pull/9255), merged 2026-10-31.

## Symptom

Search results for a calendar event shared through a channel could expose a call join link to someone outside the meeting.

## Root cause

Search enrichment withheld the structured conference field but returned the stored description, which also contained the call information.

## Fix

`get_events_for_search.rs` returns a meeting-access flag for the viewer. The search presenter strips app call details from the description for a channel-only share.

## How it was found

_not recorded_

## Prevention

`crates/macro_db_client/src/calendar_event/get_events_for_search/test.rs` checks meeting access, and `crates/search_service/src/api/search/calendar_event/test.rs` checks description filtering.

## Prior art

- [#9249](https://github.com/macro-inc/macro/pull/9249): closed the same call-link leak in calendar mention previews.
