---
pr: 13125
title: "fix(search): name a channel opened from phone Search until it loads"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): name a channel opened from phone Search until it loads

[#13125](https://github.com/macro-inc/macro/pull/13125), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

While the local cache is slow to answer, phone Search lists channels from the search service, but opening one showed it as "New Channel": the header reads the name from the channel list, which waits on that cache, and phone Search's opens passed no fallback name. Notification and inbox opens already pass the name they hold (`channelFallbackName`); the name-row and full-text opens in `MobileSearchResults` now pass the row's channel name the same way, so the opened channel shows it until the list answers. Two unit tests tap a channel's name row and its full-text match and expect the name passed to the open; the search agent guide notes it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`

## Prior art

_not recorded_
