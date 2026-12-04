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
source: backfilled
---

# fix(search): restore DM priority in Quick Access

[#6996](https://github.com/macro-inc/macro/pull/6996), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Apply the legacy DM search boost before limiting cached results. Keep empty-query browsing ordered by recency.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/client/cache-core/tests/search.rs`

## Prior art

_not recorded_
