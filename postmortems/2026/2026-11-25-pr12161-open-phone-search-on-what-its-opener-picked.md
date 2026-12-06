---
pr: 12161
title: "fix(search): open phone Search on what its opener picked"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/core/universal-input-mode.test.ts"
  - "apps/web/src/features/command/core/universal-input-mode.ts"
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/command/mobile/create-mobile-search-entry.ts"
  - "apps/web/src/features/command/mobile/mobileSearchState.test.ts"
  - "apps/web/src/features/command/mobile/mobileSearchState.ts"
  - "apps/web/src/features/command/mobile/search-starters.test.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): open phone Search on what its opener picked

[#12161](https://github.com/macro-inc/macro/pull/12161), merged 2026-11-25.

## Symptom

Opening mobile Search from a selected tag or the universal input ignored the supplied query and filters.

## Root cause

Touch Search initialized from its saved snapshot or dock session without reading the opener's entry state or route parameters.

## Fix

Read the opener query and bindings when creating the mobile search entry and use them when there is no saved entry to restore. Pass bound operators through `universal-input-mode.ts`.

## How it was found

_not recorded_

## Prevention

`MobileSearchResults.test.tsx`, `mobileSearchState.test.ts`, and `search-starters.test.ts` cover mobile entry and starter behavior.

## Prior art

None found.
