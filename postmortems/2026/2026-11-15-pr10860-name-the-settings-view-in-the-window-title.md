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
source: enriched
---

# fix(desktop): name the Settings view in the window title

[#10860](https://github.com/macro-inc/macro/pull/10860), merged 2026-11-15.

## Symptom

The desktop window title stayed at the app name while Settings was open.

## Root cause

 `SettingsRouteView` only re-exported the settings wrapper and never set the split's
display name.

## Fix

`apps/web/src/features/settings/route-views.tsx` assigns the translated Settings name on
mount. The window title can use it for the active split.

## How it was found

A native Tauri fixture showed that Settings stayed untitled after other views had named
themselves.

## Prevention

`apps/web/src/features/settings/route-views.test.tsx` verifies that the view sets its
display name.

## Prior art

None found.
