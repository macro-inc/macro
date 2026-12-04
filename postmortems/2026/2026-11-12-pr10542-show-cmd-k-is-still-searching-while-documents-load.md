---
pr: 10542
title: "fix(search): show Cmd+K is still searching while documents load"
date: 2026-11-12
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/useCommandItems.test.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/features/command/views/command-results.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "apps/web/src/lib/core/context/quickAccess/types.ts"
  - "docs/agent-guide/observability.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): show Cmd+K is still searching while documents load

[#10542](https://github.com/macro-inc/macro/pull/10542), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Typing in Cmd+K right after returning to the tab lists contacts, agent sessions and commands at once, but documents only arrive once the local cache has answered, and nothing says they are still coming. The cache engine drains when the last visible tab hides, so the first search after a return waits for it to restart and for the reads every open list replays. On dev that search took 0.7 to 2.4 s against 20 to 120 ms warm, with the list looking final the whole time.

## Fix

- `createProjectedList` reports `isSearching`: true from a new query or bucket set until its first answer (or failure), and false while a cache change replays a window already on screen. `isLoading` keeps covering both.
- Entity search exposes that as `isSearchingEntities` for typed queries. `isLoadingEntities` keeps its meaning (an empty list is loading), so a slow contact lookup does not show the status over a list the cache has already answered.
- The desktop result list and phone name search show the existing **Searching…** status under the rows through `createSteadyFlag`, so it appears only when a search has been pending for 300 ms and never flashes between keystrokes.
- A search issued while the cache changes owner is refused once the one-second read budget runs out, and nothing replayed it until the next cache write, so documents could take several more seconds. Such a query now stays pending and is replayed when the host reports the replacement engine (`onCacheGenerationChanged`).
- `quick_access.search` records `search.refresh`, separating what a person waited on after typing from background replays.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/useCommandItems.test.ts`
- `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`

## Prior art

_not recorded_
