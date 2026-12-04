---
pr: 4604
title: "fix(soup): scope optimistic-update cancellation to dependent queries"
date: 2026-07-08
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/soup/normalized-cache/operations.cancellation.test.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: backfilled
---

# fix(soup): scope optimistic-update cancellation to dependent queries

[#4604](https://github.com/macro-inc/macro/pull/4604), merged 2026-07-08.

## Symptom

Follow-up to #4464. Items moved into a closed folder still didn't appear when navigating to that folder afterwards — intermittently, and only until a hard refresh (or ~5 minutes of staleTime expiry).

The invalidation from #4464 was working: the closed folder's soup query was correctly marked stale, and navigating to the folder started a mount-refetch. The refetch was then being **cancelled mid-flight** by `cancelSoupQueries()`, which every `optimisticUpdateSoupEntity()` call ran as a blanket cancel over all in-flight soup list fetches that already had data. The most common trigger is the folder itself: opening it fires `trackBlockOpened.track()` → `optimisticUpdateSoupItemViewedAt(folderId)` on the same navigation that mounted the view, killing the folder's own contents refetch. A cancelled fetch is discarded and nothing retries, so the stale list persisted.

This also explains the symptom pattern:
- **Intermittent** — mount-order race between the query subscribing and the viewedAt tracking firing
- **Hard refresh always worked** — the cancel skips queries with `data === undefined`, so a cold initial fetch is uncancellable
- **Fixed itself after ~5 minutes** — staleTime expiry triggered a fresh mount-refetch with no interference

## Root cause

_not recorded_

## Fix

`optimisticUpdateSoupEntity()` now cancels only the queries its patch actually touches — the normalizer's dependent keys (queries containing the patched entity) — instead of every soup query. That is the full set at risk of being clobbered by a stale in-flight response, which is what the cancel exists to prevent. The existing cold-fetch guard (`data !== undefined`) is preserved.

`insertSoupEntity()` / `removeSoupEntities()` keep the blanket cancel: they patch membership across all soup queries, so the wide scope is correct there.

## How it was found

_not recorded_

## Prevention

`operations.cancellation.test.ts` replays the race with real TanStack machinery (QueryObserver + controllable queryFn): folder fetched → closed → destination invalidated → remounted mid-refetch, then:

- control: the mount-refetch lands
- an optimistic update for an unrelated entity no longer cancels it
- the folder's own viewedAt tracking no longer cancels it
- an optimistic patch of an entity **in** a list still cancels that list's in-flight refetch (the original protection)
- channel-shaped partials (nested `data.channel.id`) still resolve and cancel their dependents
- a dependent's cold initial fetch is never cancelled

Restoring the old blanket cancel makes exactly the two "does not cancel" tests fail.

## Prior art

_not recorded_
