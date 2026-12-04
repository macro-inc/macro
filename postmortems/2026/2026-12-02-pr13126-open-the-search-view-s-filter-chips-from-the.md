---
pr: 13126
title: "fix(search): open the Search view's filter chips from the keyboard"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-filters-row.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): open the Search view's filter chips from the keyboard

[#13126](https://github.com/macro-inc/macro/pull/13126), merged 2026-12-02.

## Symptom

Most desktop Search filter chips could not be opened from the keyboard. Enter on a filter or clear button could open the highlighted result instead.

## Root cause

The combobox trigger was outside the Tab order and its hidden input took focus. The list's capture-phase Enter ran before the focused chip's handler.

## Fix

`search-facet-chip.tsx` makes the triggers focusable and handles keyboard and assistive activation. `searchable-multi-select.tsx` removes the hidden input's tab stop when the trigger takes focus, and the list respects focus on the filter controls.

## How it was found

_not recorded_

## Prevention

`search-facet-chip.test.tsx` and `use-soup-view-hotkeys.test.ts` cover opening chips and avoiding the result hotkey.

## Prior art

None found.
