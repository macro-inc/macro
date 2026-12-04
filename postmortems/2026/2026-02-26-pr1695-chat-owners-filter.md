---
pr: 1695
title: "fix(soup): chat owners filter"
date: 2026-02-26
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/soup/examples/ai_tools_cli.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router/tests.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs"
severity: user-facing
source: backfilled
---

# fix(soup): chat owners filter

[#1695](https://github.com/macro-inc/macro/pull/1695), merged 2026-02-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the 500 when querying soup for chat owners

- **add api level test**
- **add db test**
- **fix sql formatting**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/soup/src/inbound/axum_router/tests.rs`
- `rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/tests.rs`

## Prior art

_not recorded_
