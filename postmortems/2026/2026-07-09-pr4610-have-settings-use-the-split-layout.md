---
pr: 4610
title: "fix(settings): have settings use the split layout"
date: 2026-07-09
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/app/component/settings/SettingsRoute.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitPanel.tsx"
  - "js/app/packages/app/component/split-layout/layout.ts"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/core/constant/SettingsState.tsx"
severity: user-facing
source: enriched
---

# fix(settings): have settings use the split layout

[#4610](https://github.com/macro-inc/macro/pull/4610), merged 2026-07-09.

## Symptom

Navigation and creation shortcuts, creation modals, and the new split command did not work normally from Settings.

## Root cause

`Root.tsx` mounted Settings through a separate route outside the standard split context.

## Fix

Settings opens in a regular split context, with a solo mode that hides app chrome. `Settings.tsx` selects the solo or split presentation, and moving Settings to a split restores the previous layout alongside it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4596](https://github.com/macro-inc/macro/pull/4596): previously addressed navigation and command-menu shortcuts in Settings.
