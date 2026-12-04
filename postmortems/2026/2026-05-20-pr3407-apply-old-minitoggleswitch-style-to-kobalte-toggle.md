---
pr: 3407
title: "fix(style): apply old MiniToggleSwitch style to Kobalte toggle"
date: 2026-05-20
area: "style"
crates: []
paths:
  - "js/app/packages/ui/components/ToggleSwitch.tsx"
  - "js/app/packages/ui/components/Tooltip.tsx"
severity: user-facing
source: enriched
---

# fix(style): apply old MiniToggleSwitch style to Kobalte toggle

[#3407](https://github.com/macro-inc/macro/pull/3407), merged 2026-05-20.

## Symptom

The shared switch no longer had the compact MiniToggleSwitch styling.

## Root cause

`js/app/packages/ui/components/ToggleSwitch.tsx` used its own larger border-based track and thumb classes.

## Fix

`ToggleSwitch` applies compact track and thumb sizes with larger touch variants. `Tooltip.tsx` also drops forced capitalization of labels.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
