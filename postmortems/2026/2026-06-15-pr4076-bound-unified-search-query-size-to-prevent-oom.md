---
pr: 4076
title: "fix(search): bound unified_search query size to prevent OOM"
date: 2026-06-15
area: "search"
crates: []
paths:
  - "rust/cloud-storage/search_service/src/api/search/simple/mod.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): bound unified_search query size to prevent OOM

[#4076](https://github.com/macro-inc/macro/pull/4076), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`unified_search` had no max query size — a large free-text paste tokenizes into N terms, each becoming a separate `has_child` clause embedding an all-terms highlight query, making query-build O(N²) across the join-shape indices, which OOM-killed cloud-storage-service. Rejects queries above 50 terms (400) and truncates each term to 80 chars.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
