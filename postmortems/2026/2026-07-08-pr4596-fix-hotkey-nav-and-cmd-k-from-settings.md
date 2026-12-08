---
pr: 4596
title: "fix(settings): fix hotkey nav and cmd k from settings"
date: 2026-07-08
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/split-layout/layout.ts"
  - "js/app/packages/core/constant/SettingsState.tsx"
  - "js/app/packages/core/constant/settingsPath.ts"
severity: user-facing
source: enriched
---

# fix(settings): fix hotkey nav and cmd k from settings

[#4596](https://github.com/macro-inc/macro/pull/4596), merged 2026-07-08.

## Symptom

Sidebar navigation shortcuts and Cmd+K did not work from Settings.

## Root cause

The navigation shortcuts were bound through the sidebar, and split actions had no route transition out of Settings.

## Fix

`Layout.tsx` mounts `GoToHotkeys` at layout scope. `useSplitLayout` handles the Settings route using shared `settingsPath.ts` helpers and the default route.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
