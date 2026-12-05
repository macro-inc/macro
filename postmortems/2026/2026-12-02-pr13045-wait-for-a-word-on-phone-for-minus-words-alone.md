---
pr: 13045
title: "fix(search): wait for a word on phone for minus-words alone"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/next-soup/soup-view/search-empty-state.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-wait-message.ts"
severity: user-facing
source: enriched
---

# fix(search): wait for a word on phone for minus-words alone

[#13045](https://github.com/macro-inc/macro/pull/13045), merged 2026-12-02.

## Symptom

Phone searches with only excluded words displayed “Search failed” or “No results” instead of asking for a search word.

## Root cause

The mobile full-text query did not honor the parsed wait state. The legacy category query also treated the service's missing-word response as a generic failure.

## Fix

Skip typed search requests while waiting for a word and map the equivalent server response to the same state for category search. Use `searchWaitMessage` in mobile and desktop results.

## How it was found

_not recorded_

## Prevention

Add request and empty-state coverage in `mobile-full-text-search.test.ts` and `MobileSearchResults.test.tsx`.

## Prior art

None found.
