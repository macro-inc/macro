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
source: backfilled
---

# fix(search): sort by updated at

[#716](https://github.com/macro-inc/macro/pull/716), merged 2025-12-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Instead of sorting by the average score of search result matches we will instead sort the results by their updated at field

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
