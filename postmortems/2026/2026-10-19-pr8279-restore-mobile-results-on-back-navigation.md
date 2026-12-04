---
pr: 8279
title: "fix(search): restore mobile results on back navigation"
date: 2026-10-19
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/use-mobile-nav.ts"
  - "apps/web/src/components/app/split-layout/layout.ts"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts"
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/create-mobile-search-entry.ts"
  - "apps/web/src/features/command/mobile/create-search-result-window.test.ts"
  - "apps/web/src/features/command/mobile/create-search-result-window.ts"
  - "apps/web/src/features/command/mobile/mobile-search-route-state.ts"
  - "apps/web/src/features/command/mobile/mobileSearchState.ts"
  - "apps/web/src/features/command/mobile/use-mobile-search-category.ts"
  - "apps/web/src/features/command/project-items.ts"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.test.ts"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/command/useCommandItems.contacts.test.ts"
  - "apps/web/src/features/command/useCommandItems.test.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/features/entity/composed/list-entity/shared.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "apps/web/src/lib/core/context/quickAccess/types.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): restore mobile results on back navigation

[#8279](https://github.com/macro-inc/macro/pull/8279), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Opening an entity from mobile Search cleared the query and search mode. Returning with Back or a swipe could show an empty search instead of the results and scroll position the user left. Rebuilding a scrolled list could briefly show a loading footer and collapse its loaded pages. Opening also updates recency, which could promote the selected entity and change the list underneath the restored scroll position.

## Fix

Each Search history entry owns its session, ordered result window, and scroll state. Opening a result preserves the displayed order before its viewed timestamp changes; covering Search captures the window before deeper native navigation can unmount it. Returning restores the entry immediately without focusing the input. Refreshes update row data in place and later pages append. Editing the query/category or starting a fresh dock search computes a fresh order.

New native dock searches carry a Search-owned session ID in route state. The router's existing comparison distinguishes visits to the same URL; query, result, and scroll snapshots stay in per-entry runtime storage.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts`
- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/mobile/create-search-result-window.test.ts`
- `apps/web/src/features/command/queries/mobile-full-text-search.test.ts`
- `apps/web/src/features/command/useCommandItems.contacts.test.ts`
- `apps/web/src/features/command/useCommandItems.test.ts`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.test.tsx`
- `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`

## Prior art

_not recorded_
