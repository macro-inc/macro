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
source: backfilled
---

# fix(search): move from Home and Chat sidebar search into the results and keep the search on Escape

[#10943](https://github.com/macro-inc/macro/pull/10943), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Home's and Chat's search fields sit in their sidebars, not in a list header, so they missed the keyboard rules #10894 gave `ListHeaderSearch`. ArrowDown and Enter stayed in the field. Escape in the field dropped focus on the page instead of the list. Escape in the list never cleared the search.

## Fix

- The key handling from `ListHeaderSearch` moves unchanged into `useListSearchKeys` (`list-search-keys.ts`), and `ListHeaderSearch` now calls it. That includes the recent-search keys Email's wide field passes as `suggestions` (ArrowDown/ArrowUp walk them before the results, Enter picks one and lands on its first row); the `ListSearchSuggestions` type moves with them. `wide`, the open and focus callbacks and the ARIA wiring stay in `ListHeaderSearch`.
- A new `ViewSidebar.Search` uses the same hook for a sidebar that is the list it searches. When it empties on Escape, it collapses through the sidebar header that opened it: the header's own open state for Home, `onSearchOpenChange(false)` where the sidebar controls it (Chat).
- Home passes its existing `focusList` as `focusResults`. Chat's rail passes its list root. ArrowDown and Enter then run each list's own "go to first item" command, so both land on the first matching row with no per-view code.
- A list header's field leaves the view when a detail replaces the list. A sidebar's field stays beside the preview or conversation, so the sidebar search clears on an Escape only while focus is inside the sidebar (`ownsEscape`, checked against `[data-view-shell-aside]`). An Escape in the preview or conversation keeps its old effect.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewSidebar.test.tsx`
- `apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/list-search.tsx`

## Prior art

_not recorded_
