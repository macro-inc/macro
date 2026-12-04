---
pr: 6085
title: "fix(mobile): pull to refresh improvement"
date: 2026-09-01
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/PullToRefresh.tsx"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/soup/search/create-search-state.ts"
severity: user-facing
source: enriched
---

# fix(mobile): pull to refresh improvement

[#6085](https://github.com/macro-inc/macro/pull/6085), merged 2026-09-01.

## Symptom

Mobile pull-to-refresh could report an inaccurate outcome or fail to refresh search results.

## Root cause

_not recorded_

## Fix

`PullToRefresh.tsx` consults native network state and changes how it handles completion. Soup refresh now refetches the relevant items or search data, and the search refetch propagates errors to its caller.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
