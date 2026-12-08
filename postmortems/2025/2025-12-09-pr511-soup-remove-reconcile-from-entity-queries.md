---
pr: 511
title: "fix?(soup): remove reconcile from entity queries"
date: 2025-12-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/Provider.tsx"
severity: user-facing
source: enriched
---

# fix?(soup): remove reconcile from entity queries

[#511](https://github.com/macro-inc/macro/pull/511), merged 2025-12-09.

## Symptom

Switching tabs incurred a quadratic reconciliation step on every entity query fetch.

## Root cause

`Provider` set a `reconcile` default on entity queries that called `find` on the old array for each new entity and ran `deepEqual` on matches.

## Fix

`Provider.tsx` removes `reconcile` from the entity query defaults. Fetches skip that nested scan, and `_reconcileEntities` remains in the file as a reference.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
