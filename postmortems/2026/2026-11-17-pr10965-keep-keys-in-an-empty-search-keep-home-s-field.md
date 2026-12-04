---
pr: 10965
title: "fix(search): keep keys in an empty search; keep Home's field open"
date: 2026-11-17
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/SidebarCreateButton.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.test.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/home/components/HomeListLayout.test.tsx"
  - "apps/web/src/features/home/components/HomeListLayout.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(search): keep keys in an empty search; keep Home's field open

[#10965](https://github.com/macro-inc/macro/pull/10965), merged 2026-11-17.

## Symptom

Enter or ArrowDown could move focus into an empty search list. Home could hide the search field while keeping its query active.

## Root cause

The shared hook focused the list before checking for a result, and the Home header let field visibility diverge from the active query.

## Fix

Attempt the first-item action before moving focus in `useListSearchKeys`. Keep the Home field visible when it has an active query so it can be edited or cleared.

## How it was found

_not recorded_

## Prevention

Cover empty results and field visibility in `ListHeader.test.tsx`, `ViewSidebar.test.tsx`, `HomeListLayout.test.tsx`, and `use-soup-view-hotkeys.test.ts`.

## Prior art

- [#10943](https://github.com/macro-inc/macro/pull/10943): changed focus and Escape behavior for the sidebar search.
