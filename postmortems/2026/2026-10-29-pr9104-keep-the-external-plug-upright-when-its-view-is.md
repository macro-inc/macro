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
source: enriched
---

# fix(ui): keep the External plug upright when its view is active

[#9104](https://github.com/macro-inc/macro/pull/9104), merged 2026-10-29.

## Symptom

The External navigation icon appeared to rotate when its view became active.

## Root cause

The sidebar and mobile dock paired an upright inactive plug with a diagonal filled icon.

## Fix

A filled icon uses the upright plug's geometry. `nav-items.ts` and `mobile-dock-views.ts` use that version for the active state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
