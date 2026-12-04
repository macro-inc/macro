---
pr: 2790
title: "fix(settings): propper settings view on mobile"
date: 2026-04-23
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/core/constant/SettingsState.tsx"
severity: user-facing
source: enriched
---

# fix(settings): propper settings view on mobile

[#2790](https://github.com/macro-inc/macro/pull/2790), merged 2026-04-23.

## Symptom

On mobile, Settings replaced the current split and hid parts of the Appearance editor and the Shortcuts tab.

## Root cause

`useSettingsState` used a mobile-only replacement path. `Settings.tsx` and `Appearance.tsx` also had mobile-specific visibility and layout rules.

## Fix

Always insert a Settings split in `SettingsState.tsx`. Use bottom tabs and a scrollable content region in `Settings.tsx`, and remove the mobile-only hiding rules from `Appearance.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1410](https://github.com/macro-inc/macro/pull/1410): Previously changed mobile settings state.
- [#1768](https://github.com/macro-inc/macro/pull/1768): Previously revised the mobile settings interface.
