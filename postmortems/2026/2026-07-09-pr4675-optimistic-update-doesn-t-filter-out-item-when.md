---
pr: 4675
title: "fix(soup): optimistic update doesn't filter out item when not matching current view"
date: 2026-07-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-grouped-soup-queries.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/queries/soup/normalized-cache/grouped-operations.ts"
severity: user-facing
source: enriched
---

# fix(soup): optimistic update doesn't filter out item when not matching current view

[#4675](https://github.com/macro-inc/macro/pull/4675), merged 2026-07-09.

## Symptom

An optimistically edited item could remain in a grouped soup view after it stopped matching the active filters.

## Root cause

`createGroupedSoupQueries` mapped cached pages without checking the active item predicate, and `syncGroupQueries` computed group keys before excluding filtered items.

## Fix

Apply the active filter when mapping grouped pages in `create-grouped-soup-queries.ts` and reuse the filter from `soup-view-context.tsx`. In `grouped-operations.ts`, give a nonmatching item no group keys so it is removed from the cache.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4536](https://github.com/macro-inc/macro/pull/4536): propagated optimistic edits to grouped list caches.
