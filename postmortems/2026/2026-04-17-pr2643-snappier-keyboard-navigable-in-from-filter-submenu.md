---
pr: 2643
title: "fix(search): snappier, keyboard-navigable In/From filter submenu"
date: 2026-04-17
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
severity: user-facing
source: enriched
---

# fix(search): snappier, keyboard-navigable In/From filter submenu

[#2643](https://github.com/macro-inc/macro/pull/2643), merged 2026-04-17.

## Symptom

Toggling a selection in the In or From filter could reset menu state.

## Root cause

Changing an active chip's ID or label could remount the chip and discard open state and search text.

## Fix

Use accessors for the changing ID and label in `js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx`. Route the popup through the shared `SearchableMultiSelect` and support controlled open state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2637](https://github.com/macro-inc/macro/pull/2637): addressed keeping these filter popups open during multi-select.
