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
source: enriched
---

# fix(ui): keep hidden switch and checkbox inputs inside their control

[#8063](https://github.com/macro-inc/macro/pull/8063), merged 2026-10-14.

## Symptom

Clicking a calendar settings switch or checkbox could blank the settings pane.

## Root cause

Focusing Kobalte's absolutely positioned hidden input scrolled an outer split wrapper because the control lacked a positioned ancestor.

## Fix

Set the roots of `Checkbox.tsx`, `RadioGroup.tsx`, and `ToggleSwitch.tsx` to relative positioning. The hidden input stays within the control.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
