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
source: enriched
---

# fix(soup): propagate in-place item edits to grouped list caches

[#4536](https://github.com/macro-inc/macro/pull/4536), merged 2026-07-07.

## Symptom

Editing a tag or another property could leave the rendered grouped Soup row stale if the item stayed in the same group.

## Root cause

`grouped-operations.ts` synchronized membership without refreshing unchanged members, and the grouped view read query data untracked.

## Fix

The grouped cache updates the item data even when its membership stays the same. External grouped cache writes bump a signal read by `create-grouped-soup-queries.ts` so rows re-evaluate.

## How it was found

_not recorded_

## Prevention

`js/app/packages/queries/soup/normalized-cache/operations.test.ts` adds a test that unchanged membership still refreshes item data.

## Prior art

None found.
