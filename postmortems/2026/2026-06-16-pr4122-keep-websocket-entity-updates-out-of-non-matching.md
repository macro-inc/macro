---
pr: 4122
title: "fix(soup): keep websocket entity updates out of non-matching grouped views"
date: 2026-06-16
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/soup/normalized-cache/grouped-operations.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.test.ts"
severity: user-facing
source: backfilled
---

# fix(soup): keep websocket entity updates out of non-matching grouped views

[#4122](https://github.com/macro-inc/macro/pull/4122), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`syncGroupedParents` reconciled membership across every grouped soup query without checking `meta.itemFilter`, so a websocket update to an already-cached entity (e.g. an email) got bucketed into unrelated grouped views — emails landing in the tasks view. Gates `nextGroupKeys` on the query item filter, mirroring `syncGroupQueries`. Fixes macro-1872.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
