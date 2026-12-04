---
pr: 10860
title: "fix(desktop): name the Settings view in the window title"
date: 2026-11-15
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/route-views.test.tsx"
  - "apps/web/src/features/settings/route-views.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): name the Settings view in the window title

[#10860](https://github.com/macro-inc/macro/pull/10860), merged 2026-11-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Settings never set its split's display name, so the window title stayed plain 'Macro' while it was open. `SettingsRouteView` now names the split 'Settings' on mount, as Drive, Tasks and Channels do. Calendar already names itself once its view has loaded (`Workspace.tsx`). The report's plain 'Macro' title for Calendar was read while the Calendar loading skeleton was still on screen (`window-08-w-title-calendar.png`), so Calendar needs no change.

Fixes https://github.com/macro-inc/macro/issues/10858

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/route-views.test.tsx`

## Prior art

_not recorded_
