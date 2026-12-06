---
pr: 3471
title: "fix(ui): dechud some dropdowns"
date: 2026-05-21
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/group-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsDefaultAndPanelRow.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsPanelSmallRow.tsx"
  - "js/app/packages/core/component/Properties/component/modal/CreatePropertyModal.tsx"
  - "js/app/packages/core/component/TabsInsetDropdown.tsx"
  - "js/app/packages/property/src/core/Root.tsx"
  - "js/app/packages/property/src/editors/popover/EditorPopover.tsx"
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(ui): dechud some dropdowns

[#3471](https://github.com/macro-inc/macro/pull/3471), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The sidebar settings menu in `js/app/packages/app/component/app-sidebar/sidebar.tsx`
removes secondary item descriptions. Soup and other dropdowns drop explicit gutters, and
`CallControlsDefaultAndPanelRow.tsx` changes how the background selector lists blur
choices.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
