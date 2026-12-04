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
source: backfilled
---

# fix(search): keep keys in an empty search; keep Home's field open

[#10965](https://github.com/macro-inc/macro/pull/10965), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Two problems with the list search fields that #10894 and #10943 introduced:

- Enter or ArrowDown on a search with no results moved focus into the empty list, so typing more went nowhere until the field was clicked again. This affected every field on `useListSearchKeys`: list headers (including Email's wide field) and the Home and Chat sidebars.
- Home's sidebar Search icon hid the field but kept the query, so the list stayed filtered with nothing showing why. When the sidebar header remounted (for example, a window narrowed and widened again), the query came back with the field hidden, and Escape could not clear it.

## Fix

**No results.** On ArrowDown/Enter the hook now asks the list's own "go to first item" command first, before moving focus. That command now reports `false` when there is no row: the shared list keys already did, and SoupView's version is changed to match. With no row, focus never leaves the field, so the field sees no blur and nothing runs on it, such as Email remembering a recent search.

The command is looked up by token in the split's scope, so when two lists share a split, the one that registered last answers. Chat's rail can sit beside a conversation that lists its calls. So a field can pass `hasResults` to answer for its own rows; Chat's rail passes its search results.

Enter on one of Email's recent searches still moves to the list. That search has only just started, and Email lands on its first row when the rows arrive.

**Home's field.** Home now controls the sidebar header's open state, as Chat and Agents already do:
- the field is open whenever a query is set, so a remounted header shows it;
- closing the field, from the icon or by emptying it from the list, clears the query.

That is what closing does in the list headers, where the field's X clears and collapses it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`
- `apps/web/src/components/view-shell/ViewSidebar.test.tsx`
- `apps/web/src/features/home/components/HomeListLayout.test.tsx`
- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`

## Prior art

_not recorded_
