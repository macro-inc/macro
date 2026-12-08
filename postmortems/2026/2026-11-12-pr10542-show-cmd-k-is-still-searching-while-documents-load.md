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
source: enriched
---

# fix(search): show Cmd+K is still searching while documents load

[#10542](https://github.com/macro-inc/macro/pull/10542), merged 2026-11-12.

## Symptom

After returning to a tab, Command-K or mobile name search could show partial results without indicating that documents were still loading.

## Root cause

Cache reads waited on engine restart, and the UI had no typed-query pending state once other sources returned results. A read refused during owner replacement also lacked prompt replay.

## Fix

Expose `isSearchingEntities` from the projected cache query and use a delayed Searching status while it waits for the first response. Replay pending searches when the replacement cache generation becomes available.

## How it was found

Development measurements showed a cold post-return search taking substantially longer than a warm query.

## Prevention

Update `MobileSearchResults.test.tsx`, `useCommandItems.test.ts` and `projected-list.test.ts` for pending search and recovery.

## Prior art

None found.
