---
pr: 9104
title: "fix(ui): keep the External plug upright when its view is active"
date: 2026-10-29
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/mobile-dock-views.ts"
  - "apps/web/src/components/app/sidebar-next/nav-items.ts"
  - "apps/web/src/components/icon/system/fill/plug-fill.svg"
severity: user-facing
source: backfilled
---

# fix(ui): keep the External plug upright when its view is active

[#9104](https://github.com/macro-inc/macro/pull/9104), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

The External rail button used Macro's upright plug when inactive and Phosphor's diagonal `plug-fill` when active, so clicking it looked like the icon rotated.

## Fix

- Add `icon/system/fill/plug-fill.svg`: the regular plug's geometry with a filled body.
- Use it as the active icon in the sidebar rail and the mobile dock.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
