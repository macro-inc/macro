---
pr: 12087
title: "fix(search): lead a name search with its three best matches"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/search-more-chats.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-more-chats.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): lead a name search with its three best matches

[#12087](https://github.com/macro-inc/macro/pull/12087), merged 2026-11-25.

## Symptom

Search's Featured Results section could fill the screen with loosely matching chats and channels before other results appeared.

## Root cause

The featured block capped other name matches but took every chat and channel name match.

## Fix

`featured-search-results.ts` ranks local name matches still visible under the current filters. The view leads with three best matches and offers remaining matching chats behind the row in `search-more-chats.tsx`.

## How it was found

_not recorded_

## Prevention

`featured-search-results.test.ts` and `search-more-chats.test.tsx` cover ranking and the expandable chat row.

## Prior art

- [#10741](https://github.com/macro-inc/macro/pull/10741): Earlier featured-name handling under a Search type filter.
