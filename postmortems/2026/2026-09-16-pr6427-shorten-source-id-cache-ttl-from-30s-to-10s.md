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
source: backfilled
---

# fix(entity_access): shorten source-id cache TTL from 30s to 10s

[#6427](https://github.com/macro-inc/macro/pull/6427), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel and team-derived access is cached per user. Reduce the stale-read window after a member is removed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
