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
source: backfilled
---

# fix(settings): have settings use the split layout

[#4610](https://github.com/macro-inc/macro/pull/4610), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Settings now opens within the normal app split context. This allows for
- hotkeys for nav and creation to work within settings
- new split command to work within settings (moves settings to a normal split)
- creation modals (like for tasks) work within settings
Some behavior notes:
- When a user opens settings, it clobbers existing splits and opens in "solo settings" mode which hides the app nav sidebar and split header. Previous split state is preserved in case the user hits "move to split", which adds settings as a split alongside their open splits.
- "Solo settings" mode will activate even if a user has multiple splits open, including settings, and closes out of all the splits except for settings. (do we want this? if not, what's the right behavior?)
- cmd+. does not work when settings is in "solo settings" mode
- settings splits use a different URL path: `/settings/<settings panel>` instead of `/component/settings/...`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
