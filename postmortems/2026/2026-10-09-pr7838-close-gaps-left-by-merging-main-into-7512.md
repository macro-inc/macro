---
pr: 7838
title: "fix(cache): close gaps left by merging main into #7512"
date: 2026-10-09
area: "cache"
crates:
  - "cache-turso"
  - "cache-wasm"
  - "client"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "crates/client/cache-turso/src/storage.rs"
  - "crates/client/cache-turso/tests/shared_conformance/calendar_points.rs"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/client/cache-wasm/src/shell.rs"
  - "crates/client/cache-wasm/src/shell/test.rs"
severity: user-facing
source: enriched
---

# fix(cache): close gaps left by merging main into #7512

[#7838](https://github.com/macro-inc/macro/pull/7838), merged 2026-10-09.

## Symptom

A cache identity reset could omit restored calendar events, a stale queue attempt could roll back a replacement, and a watch patch could send an unsafe integer to JavaScript.

## Root cause

Turso reset wrote only search rows, the queue runner failed to recheck the active attempt after asynchronous recovery, and WASM validated hit values without checking patch values.

## Fix

`cache-turso/src/storage.rs` writes derived rows on reset. `mutation-queue-runner.ts` checks the attempt before and after rollback, and `cache-wasm/src/shell.rs` checks the values from watch patches as well as hits.

## How it was found

PR review flagged two gaps, and the queue runner extraction pinned the stale rollback with an expected-failure test.

## Prevention

`calendar_points.rs` adds reset conformance coverage, `shell/test.rs` checks unsafe integers in patches, and `normalized-cache-exchange.test.ts` changes the stale-rollback test to require success.

## Prior art

- [#7512](https://github.com/macro-inc/macro/pull/7512): The merge that left the cache integration gaps.
- [#7824](https://github.com/macro-inc/macro/pull/7824): Queue extraction that recorded the rollback failure.
