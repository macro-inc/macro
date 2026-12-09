---
pr: 10943
title: "fix(search): move from Home and Chat sidebar search into the results and keep the search on Escape"
date: 2026-11-16
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.test.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/list-search.tsx"
  - "apps/web/src/components/view-shell/list-search-escape.ts"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/home/components/HomeListLayout.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(search): move from Home and Chat sidebar search into the results and keep the search on Escape

[#10943](https://github.com/macro-inc/macro/pull/10943), merged 2026-11-16.

## Symptom

ArrowDown and Enter in Home and Chat sidebar search did not move into results. Escape also did not reliably restore focus or clear the query.

## Root cause

The keyboard behavior lived within `ListHeaderSearch`, while Home and Chat rendered their search inputs in sidebars.

## Fix

`list-search-keys.ts` extracts `useListSearchKeys`. `ListHeader.tsx` and the new `ViewSidebar.Search` both use it to transfer focus and handle Escape.

## How it was found

_not recorded_

## Prevention

`ViewSidebar.test.tsx` and `view-shell/browser-test/list-search.browser.e2e.ts` cover shared sidebar search navigation.

## Prior art

- [#10894](https://github.com/macro-inc/macro/pull/10894): Added the keyboard behavior to list header searches.
