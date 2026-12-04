---
pr: 4446
title: "fix: add git blame view bad merge"
date: 2026-07-02
area: "repo"
crates: []
paths:
  - "rust/sync-service/src/d1.rs"
  - "rust/sync-service/src/durable_object.rs"
  - "rust/sync-service/src/state.rs"
  - "rust/sync-service/src/websocket.rs"
severity: user-facing
source: enriched
---

# fix: add git blame view bad merge

[#4446](https://github.com/macro-inc/macro/pull/4446), merged 2026-07-02.

## Symptom

A merge broke the sync service.

## Root cause

_not recorded_

## Fix

Update the blame code in `sync-service/src/state.rs` and `websocket.rs`, including reading peer IDs before attributing touched nodes. Clean up the D1 function formatting and the durable object imports.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
