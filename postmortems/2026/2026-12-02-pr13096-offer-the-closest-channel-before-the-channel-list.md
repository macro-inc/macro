---
pr: 13096
title: "fix(search): offer the closest channel before the channel list has loaded"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-reading.ts"
severity: user-facing
source: backfilled
---

# fix(search): offer the closest channel before the channel list has loaded

[#13096](https://github.com/macro-inc/macro/pull/13096), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After a search for a misspelled channel, Search said at once that no channel or label has that name, but its **Did you mean …?** appeared only once the whole channel list had paged in (on an account with about a hundred channels, missing at 7 s and there at 25 s, on desktop and phone alike). The line already reads every joined channel's name from the server while the list loads (`joinedChannelNamesQueryOptions`, in the operator lookup); the fix took its candidates from the paged list alone. While the channel directory is still loading, `createSearchEmptyReading` now also offers among those joined names, read under the same query key as the lookup, so no second request goes out.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/empty-states.test.tsx`

## Prior art

_not recorded_
