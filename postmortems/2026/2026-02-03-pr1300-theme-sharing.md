---
pr: 1300
title: "fix: theme sharing"
date: 2026-02-03
area: "repo"
crates: []
paths:
  - "js/app/packages/block-theme/components/ThemeEditorAdvanced.tsx"
  - "js/app/packages/block-theme/components/ThemeTools.tsx"
  - "js/app/packages/block-theme/utils/themeUtils.ts"
severity: user-facing
source: enriched
---

# fix: theme sharing

[#1300](https://github.com/macro-inc/macro/pull/1300), merged 2026-02-03.

## Symptom

The theme editor had no way to import a shared theme.

## Root cause

`ThemeTools.tsx` lacked an import action connected to a clipboard reader.

## Fix

`ThemeTools.tsx` exposes an import button and calls `importTheme` in `js/app/packages/block-theme/utils/themeUtils.ts`. The helper reads clipboard JSON, checks the theme structure, and assigns a fresh ID to the imported theme.

## How it was found

_not recorded_

## Prevention

`isThemeV1` in `themeUtils.ts` checks the required theme token objects and their numeric color values before import.

## Prior art

None found.
