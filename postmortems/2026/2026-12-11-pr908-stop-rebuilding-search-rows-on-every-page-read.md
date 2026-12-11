---
pr: 908
title: "fix(search): stop rebuilding the whole list on every page read while scrolling"
date: 2026-12-11
area: "search"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
severity: user-facing
source: written
---

# fix(search): stop rebuilding the whole list on every page read while scrolling

[#908](https://github.com/macro-inc/macro-internal/pull/908).

## Symptom

Scrolling a long Search list stuttered: each page loaded on the way down froze
the list for a moment, and the freezes grew as more results loaded.

## Root cause

Search keeps the last search's rows on screen while a new search reads on
through empty pages. The check behind that, `readsOnWithoutRows`, was a plain
function reading the page loader's `isFetching`, and every step that decides
which rows Search shows (`searchResultsCurrent`, `keptSearchRows`,
`baseEntities`, the featured-results memo) read it through more plain
functions. Each page read flips `isFetching` twice, so the whole entity list
was rebuilt and the soup store reconciled every loaded row on both flips, even
though the check stayed false while results were listed. The loader's row ids
were also re-mapped from every result on each flip.

## Fix

`readsOnWithoutRows` is a memo, so a flip that leaves it false stops there, and
the ids handed to the loader are a memo over the service results. The page
loader no longer rebuilds the list: a page read rebuilds it when its rows
arrive, and again only when the cache's read state of its mail differs.

## How it was found

A long-animation-frame and CPU profile of scrolling a long Search list on dev,
with source maps, put the largest share of Search's own time under the store
reconcile, started by the page loader's `fetchPage` and `loadMore`.

## Prevention

`soup-view-context.mount.test.tsx` counts the list rebuilds per page read in
Search: one each, where it was four. The test's service mock has no read
states, so it doesn't cover the rebuild a read-state change makes.

## Prior art

- #10273 (stop rebuilding the people list on every page): state read outside a
  memo rebuilt a whole list per page; the same failure in another list.
- #13015 added `advanceEmptyPages`, whose `isFetching` the rows came to read.
- #12756 and #13030 added the kept-rows checks that read it through plain
  functions.
