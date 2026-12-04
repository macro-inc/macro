---
pr: 6427
title: "fix(entity_access): shorten source-id cache TTL from 30s to 10s"
date: 2026-09-16
area: "entity_access"
crates:
  - "entity_access"
  - "macro_db_client"
paths:
  - "crates/entity_access/src/outbound/pg_access_repo/queries.rs"
  - "crates/macro_db_client/src/item_access/get_accessible_items.rs"
  - "crates/macro_db_client/src/item_access/validate_accessible_items.rs"
severity: user-facing
source: enriched
---

# fix(entity_access): shorten source-id cache TTL from 30s to 10s

[#6427](https://github.com/macro-inc/macro/pull/6427), merged 2026-09-16.

## Symptom

Channel and team access could continue to reflect a removed member's old membership during the cache window.

## Root cause

The source-ID and related item access caches used 30-second lifetimes.

## Fix

Set those caches to 10 seconds in `pg_access_repo/queries.rs` and the accessible-item lookup and validation modules. This shortens the stale membership window.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
