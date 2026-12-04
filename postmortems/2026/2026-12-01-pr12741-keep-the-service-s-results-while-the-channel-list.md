---
pr: 12741
title: "fix(search): keep the service's results while the channel list loads"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.test.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): keep the service's results while the channel list loads

[#12741](https://github.com/macro-inc/macro/pull/12741), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A channel search in the Search view (`in:launch budget`, `in:#launch budget`) sometimes showed "No results" while the page's own search request had returned the matching messages. The view filtered the search service's results again with the operators as the client reads them, through its own name lookups: channels from the Quick Access list, tags from the tag options, inboxes from the mail accounts. While one of those lists was still loading (a new session, a cold cache), the name reached nothing on the client, so channels and calls were dropped, or with `in:#`, `tag:` and `inbox:` every row. The service had already filtered its results by the same names.

## Fix

```
                      read operators ─┬─ client lookups ─> indexes / matchesNothing ─> feed (operators alone)
                                      └─ kinds only ─────> searchResultIndexes ───────> service results
```

The service resolves every name the operators give itself, so its results only need the kinds the typed operators reach. The client's lookups still narrow what the client lists itself, through the feed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/queries/mobile-full-text-search.test.ts`
- `apps/web/src/features/next-soup/core/search-operator-filters.test.ts`
- `apps/web/src/features/next-soup/queries/embedded-search.test.ts`
- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`

## Prior art

_not recorded_
