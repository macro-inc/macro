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
source: enriched
---

# fix(search): restore mobile results on back navigation

[#8279](https://github.com/macro-inc/macro/pull/8279), merged 2026-10-19.

## Symptom

Returning to mobile Search after opening a result could show an empty input or rebuild the list with different results and scroll position.

## Root cause

Mobile input cleared search on navigation, and result order and pagination were not captured per history entry. Opening a row also changed recency before a restored order could be recorded.

## Fix

`MobileSearchResults.tsx` and the result-window helper preserve the ordered loaded rows and scroll state with the search history entry. The mobile dock supplies an ID for a fresh search session, and restoration preserves current rows while appending later pages.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/mobile/MobileSearchResults.test.tsx` and `apps/web/src/features/command/mobile/create-search-result-window.test.ts` cover restoration and result-window behavior.

## Prior art

None found.
