---
pr: 9249
title: "fix(calendar): strip the Macro call from channel-shared mention previews"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
paths:
  - ".sqlx/query-305988961f4db0ae26c829c3a4185362f1134300cefe919efb569397271b61a6.json"
  - ".sqlx/query-4516dcc374f177843056362d6ee78825fcd40ce8c536c97013ca815287a5c5c9.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/ics.rs"
  - "crates/calendar_events/src/domain/ics/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/mention_join_link.rs"
severity: user-facing
source: enriched
---

# fix(calendar): strip the Macro call from channel-shared mention previews

[#9249](https://github.com/macro-inc/macro/pull/9249), merged 2026-10-31.

## Symptom

Channel-shared calendar mention previews exposed a meeting join link to channel members who had not been invited.

## Root cause

The preview path returned the shared event description and location directly, bypassing the stripping used by the calendar snapshot and download path.

## Fix

Extract `content_without_macro_call` in `calendar_events/src/domain/ics.rs` and apply it when `mention_previews` falls back to a channel share. Convert the description to plain text only when it contains the link.

## How it was found

_not recorded_

## Prevention

The calendar `ics` and Postgres repository tests cover link removal and preservation of unrelated description formatting.

## Prior art

None found.
