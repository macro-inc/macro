---
pr: 1366
title: "fix(soup): Improve dynamic query performance"
date: 2026-02-05
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/fixtures/dynamic_query_exhaustive.sql"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: backfilled
---

# fix(soup): Improve dynamic query performance

[#1366](https://github.com/macro-inc/macro/pull/1366), merged 2026-02-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR extends the query performance optimizations from #1362 to the dynamic query (`expanded_dynamic_cursor_soup`). The changes apply the same `TopItems` CTE pattern that dramatically improved performance for the generic cursor soup query.

**Performance Impact:** Reduces query time for large accounts (Jacob's) from ~650ms to ~130ms.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs`

## Prior art

_not recorded_
