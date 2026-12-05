---
pr: 1020
title: "fix(search): sort channel results by channel message updated_at"
date: 2026-01-15
area: "search"
crates: []
paths:
  - "rust/cloud-storage/models_search/src/unified.rs"
  - "rust/cloud-storage/search_service/src/api/search/unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): sort channel results by channel message updated_at

[#1020](https://github.com/macro-inc/macro/pull/1020), merged 2026-01-15.

## Symptom

Channels with more recent matching messages could appear below channels with older matches in unified search.

## Root cause

The channel branch of `UnifiedSearchResponseItem` in `rust/cloud-storage/models_search/src/unified.rs` derived recency from channel metadata alone.

## Fix

Use the maximum available `updated_at` among matching channel messages. Fall back to channel metadata when the message results have no timestamps.

## How it was found

_not recorded_

## Prevention

Add coverage for timestamp selection in `rust/cloud-storage/search_service/src/api/search/unified/test.rs`.

## Prior art

- [#716](https://github.com/macro-inc/macro/pull/716): introduced updated-at sorting for unified search.
