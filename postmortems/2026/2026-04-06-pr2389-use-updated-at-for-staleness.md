---
pr: 2389
title: "fix(memory): use updated_at for staleness"
date: 2026-04-06
area: "memory"
crates: []
paths:
  - "rust/cloud-storage/memory/.sqlx/query-2927c247896749abc3a07a94702655f1046994e3869605f098852ee2a2853c8c.json"
  - "rust/cloud-storage/memory/.sqlx/query-a0ccb1b43344dc0501f538d62f7b3209dfe7e2e60fa1396cfb3efff85e9d8c4d.json"
  - "rust/cloud-storage/memory/src/domain/ports.rs"
  - "rust/cloud-storage/memory/src/domain/service.rs"
  - "rust/cloud-storage/memory/src/outbound/pg_memory_repo.rs"
  - "rust/cloud-storage/memory/src/outbound/pg_memory_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(memory): use updated_at for staleness

[#2389](https://github.com/macro-inc/macro/pull/2389), merged 2026-04-06.

## Symptom

AI memory regenerated on every message after the original record aged out.

## Root cause

The memory service calculated staleness from `MemoryRecord.created_at`, which does not reflect later refreshes.

## Fix

Read and order by `updated_at` in `pg_memory_repo.rs` and return it on `MemoryRecord`. Use that timestamp for the age calculation in `memory/src/domain/service.rs`.

## How it was found

_not recorded_

## Prevention

`memory/src/outbound/pg_memory_repo/test.rs` updates `get_latest_includes_updated_at` and adds `get_latest_uses_refresh_time_for_staleness`.

## Prior art

None found.
