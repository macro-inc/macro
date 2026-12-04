---
pr: 12750
title: "fix(search): land ArrowDown on the first result; keep the arrowed row"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): land ArrowDown on the first result; keep the arrowed row

[#12750](https://github.com/macro-inc/macro/pull/12750), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `SearchbarInput` takes a `focusResults` prop for the ArrowDown past its rows. The Search view runs the list's go-to-first through `goToFirstRow`, now exported from `list-search-keys.ts` (the helper Mail's field uses), then focuses the split. Other uses of the field don't pass the prop: the command menu's Search for keeps blurring, and find in a channel keeps its own keys.
- `createFirstRowFocus` (`soup-view/first-row-focus.ts`) remembers the row it last focused. The view's featured-rows effect calls its `regrouped()`, which refocuses the first row only while that row still has the focus and the keyboard is outside the list (in the field, or nowhere in the pane). Filter and text changes still focus the first row as before.
- The Search list sets `--color-list-highlighted` to `--color-active`, as Mail's list does. On normal surfaces that is already the default, so the row looks the same there. Inverted surfaces now match Mail's.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx`
- `apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts`

## Prior art

_not recorded_
