---
pr: 12735
title: "fix(search): give the properties backfill a time window"
date: 2026-12-01
area: "search"
crates:
  - "macro_db_client"
  - "properties"
  - "search_processing_service"
  - "system_properties"
paths:
  - ".sqlx/query-4e786b7a2c45d36a2b9e504e75e37f7c69eb25e3e1eb0eab5bad1e325957643b.json"
  - ".sqlx/query-7ea1992a8d6a3e04a6609bae4bd9ff49ca1fa6bdffd50f1708f1017fed04ce8e.json"
  - ".sqlx/query-f0e87140259d264b218ab46e0f15cbcecbb16451f6a891190454e952b923e3ca.json"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261130160254_entity_properties_updated_at_brin.sql"
  - "crates/properties/src/outbound.rs"
  - "crates/properties/src/outbound/entity_ids_with_properties_test.rs"
  - "crates/properties/src/outbound/entity_properties_get_query.rs"
  - "crates/system_properties/src/outbound/pgpool.rs"
  - "crates/system_properties/src/outbound/pgpool/test.rs"
  - "docs/runbooks/search-freshness.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/api/test.rs"
  - "services/search_processing_service/src/domain/models.rs"
  - "services/search_processing_service/src/domain/ports.rs"
  - "services/search_processing_service/src/domain/service.rs"
  - "services/search_processing_service/src/domain/service/test.rs"
  - "services/search_processing_service/src/outbound/source.rs"
severity: user-facing
source: backfilled
---

# fix(search): give the properties backfill a time window

[#12735](https://github.com/macro-inc/macro/pull/12735), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

When the search indexer misses property events (an event bus outage, a consumer stall), the backfills recover most entities by their own update time: documents, projects, calendar events and chats take `updated_after` and `updated_before`. A property edit (a tag, a status, an assignee) does not change its entity's update time, so those windows miss it. The properties backfill was the only way to rewrite search's copy of an entity's properties, and it took only an entity type: recovering one outage meant reindexing every entity of that type.

## Fix

```
POST /internal/backfill/properties
  {"entity_type": "task", "updated_after": "...", "updated_before": "..."}

page n:  SELECT DISTINCT entity_id FROM (
           SELECT entity_id, entity_type FROM entity_properties
           WHERE updated_at >= after AND updated_at < before    -- block-range index
           OFFSET 0                                             -- fence
         ) window_rows
         WHERE entity_type = $1
           AND entity_id > (last id of page n-1)                -- keyset, was OFFSET
         ORDER BY 1 LIMIT 5000
         a page shorter than 5000 ends the job
```

- `entity_properties` had no index on `updated_at`, and a plain filter would read the whole table on every page. Its rows land in near `updated_at` order (every write sets it to now), so a BRIN index narrows a recent window to a few block ranges at a size of kilobytes and almost no write cost.
- The window is made for recent outages, under about a day old. A row updated later lands in an old block range too, so a window's cost grows with its age. Sampled on production's table, a window a few hours old shared about 2% of its block ranges with newer rows, a day old about 9%, two days about 15%, and a one-hour window a week back about 30%; each such range is read in full. A b-tree on `updated_at` would be exact at any age, but it adds an index write to every row version of a busy table for a rarely run backfill, and its gigabytes are not worth it.
- The window scan sits behind `OFFSET 0`, with the type and the cursor applied outside it. Without the fence, a reused (generic) plan cannot tell how few rows those two remove, and intersects the window with a scan of the whole `entity_id` index (1.9-17.6 s on the seed, against 25-30 ms with it).
- Each page scans the window again. A page shorter than the page size (5,000 entities) ends the job, so a window with fewer entities of the type costs one scan, not two.
- `updated_before` requires `updated_after`, and the request is refused (422) otherwise. The index narrows a window only by its start: a window with only an end read the whole table on every page.
- The windows find property edits by `updated_at`, and one writer did not set it: the status write of an imported task (`update_task_status` in `system_properties`). It now sets `updated_at` like every other write of `entity_properties`.
- Pages now continue after the last entity id instead of by `OFFSET`. With a window that ends in the past, an entity edited while the backfill runs leaves the window, and an `OFFSET` page would then skip a different entity. Without a window the keyset also replaces an offset that read every earlier entity again on each page.
- Each page runs under a 60-second `statement_timeout` in its own read transaction. The backfill reads the replica pool, which sets none.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/properties/src/outbound/entity_ids_with_properties_test.rs`

## Prior art

_not recorded_
