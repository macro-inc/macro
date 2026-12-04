---
pr: 3070
title: "fix(ui): better theme tools"
date: 2026-05-05
area: "ui"
crates: []
paths:
  - "js/app/packages/theme/components/ThemeCrud.tsx"
  - "js/app/packages/theme/components/ThemeEditorAdvanced.tsx"
  - "js/app/packages/theme/components/ThemeList.tsx"
  - "js/app/packages/theme/components/ThemeTools.tsx"
  - "js/app/packages/theme/signals/themeReactive.ts"
  - "js/app/packages/theme/types/themeTypes.ts"
  - "js/app/packages/theme/utils/themeUtils.ts"
severity: user-facing
source: enriched
---

# fix(ui): better theme tools

[#3070](https://github.com/macro-inc/macro/pull/3070), merged 2026-05-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Extract per-theme actions into `theme/components/ThemeCrud.tsx`, which checks whether a theme belongs to the user. Rework the editor toolbar in `ThemeTools.tsx` around the invert and save actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
