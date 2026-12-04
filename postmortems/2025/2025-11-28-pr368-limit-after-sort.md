---
pr: 368
title: "fix(pagination): limit after sort"
date: 2025-11-28
area: "pagination"
crates: []
paths:
  - "rust/cloud-storage/models_pagination/src/cursor.rs"
severity: user-facing
source: enriched
---

# fix(pagination): limit after sort

[#368](https://github.com/macro-inc/macro/pull/368), merged 2025-11-28.

## Symptom

A paginated response could leave out records that belonged on the page in the requested sort order.

## Root cause

In `models_pagination/src/cursor.rs`, `iter.take(limit)` ran before the optional sort by cursor value. Anything after the limit was excluded from sorting.

## Fix

When `ensure_sort` is set, collect and sort the iterator before truncating it to `limit`. When no sort is requested, keep taking only the requested number of items.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
