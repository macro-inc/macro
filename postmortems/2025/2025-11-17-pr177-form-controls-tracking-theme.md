---
pr: 177
title: "fix(ui): form controls tracking + theme"
date: 2025-11-17
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/core/component/AI/component/input/ToolsetSelector.tsx"
  - "js/app/packages/core/component/FormControls/Button.tsx"
  - "js/app/packages/core/component/FormControls/DropdownMenu.tsx"
severity: user-facing
source: enriched
---

# fix(ui): form controls tracking + theme

[#177](https://github.com/macro-inc/macro/pull/177), merged 2025-11-17.

## Symptom

Dropdown triggers ignored the requested theme, and form button labels had extra letter spacing.

## Root cause

In `FormControls/DropdownMenu.tsx` the trigger hardcoded the primary theme. `FormControls/Button.tsx` applied `tracking-wide` to every button label.

## Fix

The dropdown trigger now forwards `props.theme`, and `UnifiedListView.tsx` explicitly selects the primary theme for its dropdown. The shared button drops `tracking-wide`, and `ToolsetSelector.tsx` removes its unused tooltip wrapper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
