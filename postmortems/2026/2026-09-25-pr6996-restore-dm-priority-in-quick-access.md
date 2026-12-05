---
pr: 6996
title: "fix(search): restore DM priority in Quick Access"
date: 2026-09-25
area: "search"
crates:
  - "cache-core"
  - "client"
paths:
  - "crates/client/cache-core/src/search.rs"
  - "crates/client/cache-core/tests/search.rs"
severity: user-facing
source: enriched
---

# fix(search): restore DM priority in Quick Access

[#6996](https://github.com/macro-inc/macro/pull/6996), merged 2026-09-25.

## Symptom

Matching DMs could rank below document results in cached Quick Access search.

## Root cause

The cache's `fuzzy_freshness_score` blended relevance and freshness without the legacy DM boost.

## Fix

Boost the score of matching DM documents in `cache-core/src/search.rs` before result limiting. Leave the separate empty-query recency ordering in place.

## How it was found

_not recorded_

## Prevention

Add `matching_dms_rank_above_documents_without_changing_recent_browse` in `crates/client/cache-core/tests/search.rs`.

## Prior art

None found.
