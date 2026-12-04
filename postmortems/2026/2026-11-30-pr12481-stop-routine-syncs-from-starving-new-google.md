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
source: enriched
---

# fix(calendar): stop routine syncs from starving new Google calendars

[#12481](https://github.com/macro-inc/macro/pull/12481), merged 2026-11-30.

## Symptom

Newly connected Google calendars could stay on Syncing while routine work was published ahead of their imports.

## Root cause

The outbox drained by original creation time, so re-armed routine rows retained their old priority. Each drain round also published only a small batch.

## Fix

The outbox records when each row was armed and orders first imports ahead of routine work. `calendar_outbox` sends batched SQS requests and drains more rows per round.

## How it was found

_not recorded_

## Prevention

`services/calendar_service/src/calendar_outbox/test.rs` covers drain ordering and batching, and `crates/calendar_events/src/outbound/pg/test.rs` covers re-arming.

## Prior art

None found.
