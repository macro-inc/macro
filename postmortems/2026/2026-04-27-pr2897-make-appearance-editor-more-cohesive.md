---
pr: 2897
title: "fix(ui): make appearance editor more cohesive"
date: 2026-04-27
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/theme/components/ThemeEditorAdvanced.tsx"
  - "js/app/packages/theme/components/ThemeEditorBasic.tsx"
  - "js/app/packages/theme/components/ThemeList.tsx"
  - "js/app/packages/theme/components/ThemeTools.tsx"
  - "js/app/packages/ui/components/Panel.tsx"
severity: user-facing
source: enriched
---

# fix(ui): make appearance editor more cohesive

[#2897](https://github.com/macro-inc/macro/pull/2897), merged 2026-04-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Rearrange `Appearance.tsx` into a top panel for tools and basic editing and separate panels for the theme list and advanced editor. Use a responsive grid for the lower panels and update the theme component styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
