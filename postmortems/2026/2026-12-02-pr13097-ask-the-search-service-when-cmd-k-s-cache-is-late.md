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
source: enriched
---

# fix(search): ask the search service when Cmd+K's cache is late

[#13097](https://github.com/macro-inc/macro/pull/13097), merged 2026-12-02.

## Symptom

Cmd+K could show Searching… without matches for up to 25 seconds while the local cache was unavailable.

## Root cause

Classic typed name search depended on Quick Access's cache-only projected list.

## Fix

Add a delayed search-service source to `useEntitySearch` for unfinished cache reads. Wire it into command menu and mobile results and merge the service names with the existing sources.

## How it was found

The PR body cites a reported 25-second wait.

## Prevention

The global search browser fixture adds a stalled-cache case that displays service results.

## Prior art

None found.
