---
pr: 9364
title: "fix(tabs): size desktop tabs like browser tabs with even padding"
date: 2026-11-04
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/tab-layout/DesktopTabStrip.tsx"
severity: user-facing
source: backfilled
---

# fix(tabs): size desktop tabs like browser tabs with even padding

[#9364](https://github.com/macro-inc/macro/pull/9364), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Desktop tabs were narrow (176px max) and their padding was uneven, with the close button nearly filling the tab's height.

## Fix

- Tabs prefer 224px and shrink down to 76px, similar to Firefox.
- Tabs are 32px tall with an even 4px inset around the close button and matching text padding.
- When tabs reach their minimum width, the strip scrolls horizontally with a hidden scrollbar and keeps the active tab in view.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
