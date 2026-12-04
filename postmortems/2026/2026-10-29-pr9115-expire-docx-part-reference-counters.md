---
pr: 9115
title: "fix(storage): expire docx part reference counters"
date: 2026-10-29
area: "storage"
crates:
  - "macro_sha_count_client"
  - "sha_cleanup_worker"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "crates/macro_sha_count_client/AGENTS.md"
  - "crates/macro_sha_count_client/Cargo.toml"
  - "crates/macro_sha_count_client/src/increment_count.rs"
  - "crates/macro_sha_count_client/src/lib.rs"
  - "crates/macro_sha_count_client/src/test.rs"
  - "services/sha_cleanup_worker/AGENTS.md"
  - "services/sha_cleanup_worker/Cargo.toml"
  - "services/sha_cleanup_worker/src/service/redis/increment.rs"
severity: user-facing
source: backfilled
---

# fix(storage): expire docx part reference counters

[#9115](https://github.com/macro-inc/macro/pull/9115), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

On 2026-10-28 the shared production cache hit maxmemory. Nearly all of its ~7.7M keys were `sha:<hash>` docx part reference counters from `macro_sha_count_client`, and none had an expiry. The eviction policy is volatile-lru, so nothing could be evicted, and every Redis write from every service sharing the cache failed with OOM until the cluster was resized.

## Fix

- `increment_counts` sends `INCR`, `EXPIRE` and the `bucket:sha-delete` `SREM` for every SHA in one MULTI/EXEC, so a counter is never created without an expiry, and each save restarts it.
- `sha_cleanup_worker` writes a recounted value back with `INCRBY` + `EXPIRE` in one MULTI/EXEC, using the same `SHA_REFERENCE_TTL`.
- `SHA_REFERENCE_TTL` is 30 days.
- `macro_sha_count_client` gains a test against Redis (CI's cloud storage test job runs `redis:7`), and both `AGENTS.md` files document the rule.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
