---
pr: 4894
title: "fix(search): do not block search view render on initial all-soup call"
date: 2026-07-15
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(search): do not block search view render on initial all-soup call

[#4894](https://github.com/macro-inc/macro/pull/4894), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a cold load, the soup provider's memos read `itemsQuery.data` before any data exists, which suspends SplitPanel's `<Suspense>` and blanks the entire view (search bar and filters included) until the initial all-soup call resolves. Guard the read on `isLoading` so the chrome renders immediately and only the list region waits on data — the search bar is usable (and returns search-service results) while the initial feed is still in flight.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
