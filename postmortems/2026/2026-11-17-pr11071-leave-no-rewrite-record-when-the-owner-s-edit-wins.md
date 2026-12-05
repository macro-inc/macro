---
pr: 11071
title: "fix(routines): leave no rewrite record when the owner's edit wins"
date: 2026-11-17
area: "routines"
crates:
  - "scheduled_action"
paths:
  - ".sqlx/query-4aeb3b44abc3da42813bfa23220836d5eac38738e79dfa3214028c4c49cbef1a.json"
  - "crates/scheduled_action/src/outbound/pg_code_upgrades.rs"
  - "crates/scheduled_action/src/outbound/pg_code_upgrades/test.rs"
severity: user-facing
source: enriched
---

# fix(routines): leave no rewrite record when the owner's edit wins

[#11071](https://github.com/macro-inc/macro/pull/11071), merged 2026-11-17.

## Symptom

Routine history could report a code rewrite that never applied after the owner saved a concurrent edit.

## Root cause

`PgCodeUpgrades::save_rewrite` marked the claim rewritten even if the revision-checked save updated zero rows.

## Fix

Check the affected row count in `pg_code_upgrades.rs`. If the owner's edit won, delete the running claim within the same transaction.

## How it was found

_not recorded_

## Prevention

Added the stale-save case in `scheduled_action/src/outbound/pg_code_upgrades/test.rs`.

## Prior art

None found.
