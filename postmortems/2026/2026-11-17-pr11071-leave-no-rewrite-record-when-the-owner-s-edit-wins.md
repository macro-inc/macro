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
source: backfilled
---

# fix(routines): leave no rewrite record when the owner's edit wins

[#11071](https://github.com/macro-inc/macro/pull/11071), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A code upgrade claims a routine's rewrite for an SDK, rewrites the code with a model, and saves it only if the routine is still at the revision the run started from. When the owner saved an edit in between, the rewrite was rightly dropped, but its upgrade row was still marked `rewritten` with the model's task. The routine's history then showed a rewrite that never applied.

## Fix

- `PgCodeUpgrades::save_rewrite`: when saving the task changes no row, the run's `running` claim for that SDK is deleted, in the same transaction, instead of being marked `rewritten`. The owner's edit was checked against the current SDK when it was saved, so no record is needed.
- The query is index-backed: `(action_id, to_sdk)` is the table's unique key.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
