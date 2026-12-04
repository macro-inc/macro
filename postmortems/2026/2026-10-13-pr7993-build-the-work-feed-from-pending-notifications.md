---
pr: 7993
title: "fix(soup): build the work feed from pending notifications only"
date: 2026-10-13
area: "soup"
crates:
  - "macro_db_client"
  - "soup"
paths:
  - "crates/macro_db_client/migrations/20261013193738_user_notification_user_pending_idx.down.sql"
  - "crates/macro_db_client/migrations/20261013193738_user_notification_user_pending_idx.up.sql"
  - "crates/soup/fixtures/work_feed.sql"
  - "crates/soup/src/domain/models.rs"
  - "crates/soup/src/outbound/pg_soup_repo/work_feed.rs"
  - "crates/soup/src/outbound/pg_soup_repo/work_feed/query.sql"
  - "crates/soup/src/outbound/pg_soup_repo/work_feed/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): build the work feed from pending notifications only

[#7993](https://github.com/macro-inc/macro/pull/7993), merged 2026-10-13.

## Symptom

The home work feed's candidate query (`work_feed_soup_page`) has been slow since it shipped in #7821. From Oct 11 to Oct 13, 66% of its calls failed: the read replica cancels them after about 30 s with `canceling statement due to conflict with recovery`. 89% of the work feed's `page` spans errored over the same period. Some of those failures take only about a second. Once slow queries push the replica behind, it cancels any conflicting query almost immediately, so the slow ones take fast ones down with them. In Datadog DBM, the slow executions mostly wait on disk reads (`DataFileRead`, `BufferIO`). Datadog never captured a plan for this query because its SQL is longer than the replica's `track_activity_query_size` (4096).

Two parts of the query scale with the viewer's whole history:
1. **`attention`** joined every non-deleted notification the viewer ever received, done ones included, grouped them by item, and only then kept items with one not done. It ran on every page.
2. **Own-work candidates** looked up attention by scanning every notification ever sent on that item, for all users, then probing `user_notification` for each one.

## Root cause

_not recorded_

## Fix

**1. Read only pending notifications** (`fix(soup)` commit)
- Attention is the newest **pending** (unseen or seen) notification. The `pending` CTE reads only those, through a new partial index `idx_user_notification_user_pending (user_id, created_at DESC) INCLUDE (notification_id) WHERE deleted_at IS NULL AND state <> 'done'`. It is built once, and both streams look attention up there.
- Notification rows are fetched by primary key, one per pending row. Postgres misestimates both sides of this join by 20–50×, and the hash join it then prefers reads the whole `notification` table, which is 1.1 GB in prod.
- The own-work lookup stays per-row (`OFFSET 0`), so that stream keeps its touch order and stops at the page limit.
- **Behavior change:** a newer **done** notification no longer places an item. This matches the `work_feed` service, which already takes `attention_at` from active notifications only (`WorkFeedNotifications::active`, which returns unseen or seen). The new `doc-H` fixture case fails on main.

**2. Read attention only back to the page's own-work floor** (`perf(soup)` commit)
- A full page of the viewer's own work (`limit` items) is `limit` distinct items, each placed at or after the oldest touch among them. So nothing placed earlier can reach the page.
- The pending set is therefore read only from that floor: an index range scan over recent notifications rather than the viewer's whole pending history. On later pages the floor is computed after the cursor.
- Attention mode, and viewers with less than a page of own work, have no floor and read every pending notification.
- An own-work candidate whose attention predates the floor reports `attention_at = None`. Nothing reads that value (`work_feed` recomputes attention from notifications), and it cannot move the candidate.

## How it was found

_not recorded_

## Prevention

- `cargo test -p soup --all-features --lib`: 310 passed, run against a private Postgres 14 with migrations applied.
- New `every_page_size_matches_the_whole_feed`: every page size from 1 to 11 must equal the head of the fixture's known feed. A deliberately wrong floor (applied without a full page) makes it fail.
- The `doc-H` case fails on main's query, which ranks it first by its done T15 notification. It passes here.
- `cargo clippy -p soup --all-features -- -D warnings` (offline) and `just check` pass.

## Prior art

_not recorded_
