---
pr: 716
title: "fix(search): sort by updated at"
date: 2025-12-18
area: "search"
crates: []
paths:
  - "rust/cloud-storage/models_search/src/unified.rs"
  - "rust/cloud-storage/search_service/src/api/search/unified.rs"
  - "rust/cloud-storage/search_service/src/api/search/unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): sort by updated at

[#716](https://github.com/macro-inc/macro/pull/716), merged 2025-12-18.

## Symptom

Unified search ranked results by match score when the expected order was most recently updated first.

## Root cause

`search_service/src/api/search/unified.rs` sorted the response using `UnifiedSearchResponseItem::average_score`.

## Fix

Expose a common `updated_at` accessor in `models_search/src/unified.rs`. Use `sort_unified_search_results` to sort results by that timestamp in descending order.

## How it was found

_not recorded_

## Prevention

`test_sort_unified_search_results` in `search_service/src/api/search/unified/test.rs` verifies update-time ordering across mixed entity types.

## Prior art

None found.
