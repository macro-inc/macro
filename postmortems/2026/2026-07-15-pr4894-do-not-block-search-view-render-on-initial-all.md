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
source: enriched
---

# fix(search): do not block search view render on initial all-soup call

[#4894](https://github.com/macro-inc/macro/pull/4894), merged 2026-07-15.

## Symptom

On a cold load, the search bar and filters stayed blank until the initial unified-list feed loaded.

## Root cause

`SoupViewContextProvider` read `itemsQuery.data` in memos while the query was loading, suspending the enclosing split panel.

## Fix

Add a guarded data accessor in `soup-view-context.tsx` and use it for the provider's reads. This allows the search controls to render while the list waits for its feed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
