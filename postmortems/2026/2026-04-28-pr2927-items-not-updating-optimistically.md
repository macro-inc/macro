---
pr: 2927
title: "fix(soup): items not updating optimistically"
date: 2026-04-28
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/import-linear/ImportLinear.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.test.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(soup): items not updating optimistically

[#2927](https://github.com/macro-inc/macro/pull/2927), merged 2026-04-28.

## Symptom

Some list items did not reflect optimistic updates.

## Root cause

The list cache operations targeted `soupKeys.items._def` while active queries used `soupKeys.astItems._def`.

## Fix

Use the AST list key in `queries/soup/normalized-cache/operations.ts` and import invalidation. Cancel and invalidate matching AST list queries during bulk copy in `macro-entity/src/queries/dss.ts`.

## How it was found

_not recorded_

## Prevention

Update the list cache seed and dependent query keys in `normalized-cache/operations.test.ts`.

## Prior art

None found.
