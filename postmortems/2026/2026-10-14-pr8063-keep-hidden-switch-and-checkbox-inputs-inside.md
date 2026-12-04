---
pr: 8063
title: "fix(ui): keep hidden switch and checkbox inputs inside their control"
date: 2026-10-14
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Checkbox.tsx"
  - "apps/web/src/components/ui/components/RadioGroup.tsx"
  - "apps/web/src/components/ui/components/ToggleSwitch.tsx"
severity: user-facing
source: backfilled
---

# fix(ui): keep hidden switch and checkbox inputs inside their control

[#8063](https://github.com/macro-inc/macro/pull/8063), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking the "Show team calendars" switch or a teammate checkbox in Calendar settings blanked the whole settings pane. Kobalte's hidden input is absolutely positioned, and with no positioned ancestor inside the settings scroller, focusing it scrolled an outer `overflow-hidden` split wrapper by 1000+px instead. Making the `ToggleSwitch`, `Checkbox` and `RadioGroup.Item` roots `relative` keeps the input inside its own control everywhere these primitives are used.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
