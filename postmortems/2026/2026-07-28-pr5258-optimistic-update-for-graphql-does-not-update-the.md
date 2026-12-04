---
pr: 5258
title: "fix(property): optimistic update for graphql does not update the view"
date: 2026-07-28
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/properties/entity.test.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
severity: user-facing
source: backfilled
---

# fix(property): optimistic update for graphql does not update the view

[#5258](https://github.com/macro-inc/macro/pull/5258), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This is a temporary fix to allow optimistic updates to properties to propagate to the views in the case of task group by which is a bit complicated and still uses tanstack queries to build the view and so the tanstack cache still needs to be updated to reflect the new state.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/properties/entity.test.tsx`

## Prior art

_not recorded_
