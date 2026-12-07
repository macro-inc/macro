---
pr: 2267
title: "fix(search): update sort script"
date: 2026-03-30
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/builder.rs"
severity: user-facing
source: enriched
---

# fix(search): update sort script

[#2267](https://github.com/macro-inc/macro/pull/2267), merged 2026-03-30.

## Symptom

_not recorded_

## Root cause

`updated_at_sort` in `opensearch_client/src/search/builder.rs` used the date value's `.millis` access in the sort script before the version bump.

## Fix

Convert sent and updated date values with `toInstant().toEpochMilli()`. The sort keys remain epoch milliseconds.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
