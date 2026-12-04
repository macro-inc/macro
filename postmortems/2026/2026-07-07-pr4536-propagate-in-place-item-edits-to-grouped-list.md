---
pr: 4536
title: "fix(soup): propagate in-place item edits to grouped list caches"
date: 2026-07-07
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-grouped-soup-queries.ts"
  - "js/app/packages/queries/soup/normalized-cache/grouped-operations.ts"
  - "js/app/packages/queries/soup/normalized-cache/index.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.test.ts"
severity: user-facing
source: backfilled
---

# fix(soup): propagate in-place item edits to grouped list caches

[#4536](https://github.com/macro-inc/macro/pull/4536), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Toggling a tag (or any edit that doesn't move an item between groups) updated the soup caches but never the rendered rows — grouped cache sync only reconciled group membership, leaving the stale item in place, and grouped views read group data untracked so even parent-page patches went unseen. Refreshes the item data on membership-unchanged syncs and bumps a version signal from the grouped cache mutators that grouped views subscribe to.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
