---
pr: 13097
title: "fix(search): ask the search service when Cmd+K's cache is late"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/queries/service-search.test.ts"
  - "apps/web/src/features/command/queries/service-search.ts"
  - "apps/web/src/features/command/useCommandItems.test.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/features/soup/search/service-debounce.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(search): ask the search service when Cmd+K's cache is late

[#13097](https://github.com/macro-inc/macro/pull/13097), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The precedent is the `@` menu, whose people read the server when the cache hasn't answered within two seconds (`localBudgetMs`), and Command K's **Search for**, which already lists search-service results. `useEntitySearch` now takes a `serviceSearch` source, as it takes `contactDiscovery`:

- **When it starts:** once a typed search has waited `CACHE_SEARCH_BUDGET_MS` (2 s) for the cache, or the cache list has failed, `cacheLate` turns on. While it's on, every typed query also goes to the search service, until the query is cleared.
- **What it asks:** `useCommandServiceSearch` sends the Search view's base request with `search_on: name` and 25 results a page. It asks once typing pauses, debounced like Search's service search (`SERVICE_SEARCH_DEBOUNCE_MS`, 300 ms, moved to a shared module), because Cmd+K's own query trails the text by only 60 ms.
- **Category:** a picked category names its kinds with `type:` in the request, so the 25-row limit counts only those (Channels and DMs `channel`, Documents `doc` and `folder`, Tasks `task`, Agents `agent`). All asks for every kind; People and Projects don't ask.
- **When nothing is asked:** with `ENABLE_SEARCH_SERVICE` off, or for text the service doesn't search (quotes alone), the source isn't asking (`isAsking`). Nothing reads as loading, and the notice follows the cache alone.
- **No suspending:** rows are read only once the query is ready (`queryReadyGate`), because reading a pending query's data suspends the nearest Suspense boundary.
- **Rows:** `serviceResultItem` maps each result to the Quick Access row for the same item (channel or DM, task, note, document, chat, and so on). Rows are kept to the buckets of the category picked, and listed after the cache's rows, which win for the same id. A late cache answer still joins them. While the next query loads, rows from the service's previous answer stay listed only as far as their names still match the text (`filterQuickAccessItems`), as a pending cache search keeps its rows. So typing doesn't flash rows away, and no stale rows show.
- **"Searching…":** it stops once the service has answered for a late cache.
- **Hosts:** Cmd+K (`CommandMenu` through `useCommandItems`) and phone Search's name list (`MobileSearchResults`) pass the source.

One `command.search_service_fallback` span per query the service is asked for records `search.fallback_reason` (`cache_late` or `cache_error`), the query length, the result count and whether it answered, failed (an error on the span) or was superseded. `searchBase` in `embedded-search.ts` is exported so the fallback asks with the same base search as Search and **Search for**.

## How it was found

_not recorded_

## Prevention

- `useCommandItems.test.ts`:
  - the service is asked only after the budget, its names list, and the notice clears;
  - a cache error brings it in at once;
  - a cache that answers in time never asks it.

  - typing `budget` one key every 80 ms with the cache failing sends one request, not six.

  All but the third fail without the change.
- `service-search.test.ts` covers the bucket mapping.
- The universal-input browser suite gains a `stalled-cache` fixture flag (the fixture's cache keeps a typed search pending with no rows). A Cmd+K test checks that "Scope guide" lists from the service, that "Searching…" clears, and that the request carries `search_on: name`. It fails without the change.

## Prior art

_not recorded_
