---
pr: 3424
title: "fix(settings): return settings to previous tab state, try a more standard settings position"
date: 2026-05-20
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/core/constant/SettingsState.tsx"
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(settings): return settings to previous tab state, try a more standard settings position

[#3424](https://github.com/macro-inc/macro/pull/3424), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Settings hotkeys in `js/app/packages/app/component/GlobalHotkeys.tsx` reuse open
settings or open them through the split layout. The sidebar exposes individual settings
destinations, and `Settings.tsx` and `SettingsState.tsx` restore separate account, team,
mobile app, and agent tabs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
