---
pr: 12481
title: "fix(calendar): stop routine syncs from starving new Google calendars"
date: 2026-11-30
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-0cc83f9b64e29b6e672bbe95d7f5d4a69aefd43f2cccd11369600050293d9d3b.json"
  - ".sqlx/query-35a9b2995e4aeb5738f87b7acc3f596dcac65b28e91e327e36c3955029d152f7.json"
  - ".sqlx/query-603c9dc459912a975ed039aba2a9c70d948488e8f76fdf1ec83b8414aafe2e41.json"
  - ".sqlx/query-78d14b4fdf8b283f829cab5a53c44ec365326319e162cec3b6ce8a8c130f8a78.json"
  - ".sqlx/query-922047410f05e4563b8589bfcbbc8b3d9eae022fdd11c07989b0b31a1a504159.json"
  - ".sqlx/query-b23222ffc69a568fc9ef3d468dcaab204425a7d4663f9db4ead297ab07642b3f.json"
  - ".sqlx/query-b3a0de595be7ca430af986daf7cac2fb877b98beb921c31af028debb92749fbb.json"
  - ".sqlx/query-d80c1d38b3f6fdeac955b2ee8c1ee97c4ef692ab5e17de8f3f100450014ef3cd.json"
  - ".sqlx/query-dd629fc580909201adac16956a91cd89af2ccab72fcd635dec19d3f252a303c1.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/macro_db_client/migrations/20261130160250_calendar_sync_outbox_armed_at.sql"
  - "crates/macro_db_client/migrations/20261130160251_index_calendar_sync_outbox_armed_concurrently.sql"
  - "crates/macro_db_client/migrations/20261130160252_drop_calendar_sync_outbox_created_index_concurrently.sql"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/backfill_queue.rs"
  - "services/calendar_service/src/calendar_outbox.rs"
  - "services/calendar_service/src/calendar_outbox/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): stop routine syncs from starving new Google calendars

[#12481](https://github.com/macro-inc/macro/pull/12481), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Newly connected Google calendars could sit on "Syncing" with no events, and reconnecting didn't help. The calendar outbox drain always published the oldest unpublished row by `created_at`, at most 50 a round with a five second pause between rounds. Every routine Google sync re-arms its account's existing outbox row (`published_at = NULL`) and keeps the row's original `created_at`. Once routine re-arms arrived about as fast as the drain published, every round went to older accounts' routine syncs. Rows created after them, a new inbox's first import above all, never went out, and neither did the newest accounts' routine syncs.

## Fix

- **Order by when a row was armed.** `calendar_sync_outbox` gains `armed_at`, stamped on insert (column default) and on every re-arm: the five-minute schedule, the push-driven schedule, the reaper, a retried import on reconnect, and a delivery returned while sync is switched off. A row re-armed every cycle now waits behind rows armed before it, never behind rows merely created before it, so no row waits more than one cycle.
- **First imports first.** A `routine` flag is set true by the two schedulers (a sync of an already synced account) and false by inserts and retried imports. The reaper and the returned-delivery path leave it as it was. The drain orders by `(routine, armed_at, id)`.
- **Headroom.** The drain claims up to ten rows per transaction and sends them as one SQS `SendMessageBatch`, up to 500 rows a round instead of 50. A round that publishes its limit starts the next round at once instead of sleeping. The higher limit is what keeps the scheduler and reaper on their five-second interval: at 50, routine re-arms alone would soon fill every round, and both queries would run back to back.
- **Visibility.** `calendar.sync_scheduler` records `outbox_depth` and `oldest_armed_seconds` after each round's publish, so a backlog shows in traces without reading the database.

## How it was found

_not recorded_

## Prevention

`rearmed_routine_syncs_never_starve_a_newer_row` connects more routine accounts than one round publishes, re-arms them every round through the real scheduler, and connects one new inbox. On main, the first import was still unpublished after two rounds, and the 10 newest routine accounts never published. With this change, the first import goes out in the first round and every routine account within two rounds. Repository tests cover the `routine` flag on the schedule and retry paths.

## Prior art

_not recorded_
