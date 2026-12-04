---
pr: 3620
title: "fix(ui): single check"
date: 2026-05-28
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/group-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsDefaultAndPanelRow.tsx"
  - "js/app/packages/channel/Call/CallDeviceList.tsx"
  - "js/app/packages/channel/Call/CallOverlay.tsx"
  - "js/app/packages/ui/components/Checkbox.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): single check

[#3620](https://github.com/macro-inc/macro/pull/3620), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`group-dropdown.tsx` replaces its custom active-state indicator with `SingleSelectCheck`. The mobile filter drawer uses the shared selection indicator as well.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
