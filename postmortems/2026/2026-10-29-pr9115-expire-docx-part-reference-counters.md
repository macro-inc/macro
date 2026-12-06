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
source: enriched
---

# fix(storage): expire docx part reference counters

[#9115](https://github.com/macro-inc/macro/pull/9115), merged 2026-10-29.

## Symptom

The shared Redis cache reached maxmemory and rejected writes with out-of-memory errors.

## Root cause

DOCX part reference counters made up almost all cache keys and lacked expiry. The volatile eviction policy could not evict them.

## Fix

Set a 30-day TTL atomically when incrementing references in `macro_sha_count_client`. Apply the same TTL when the cleanup worker writes back recounted values.

## How it was found

Cache inspection found roughly 7.7 million keys, almost all non-expiring reference counters.

## Prevention

Added counter TTL coverage in `macro_sha_count_client/src/test.rs`.

## Prior art

None found.
