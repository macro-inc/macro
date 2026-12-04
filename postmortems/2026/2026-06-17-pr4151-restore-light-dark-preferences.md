---
pr: 4151
title: "fix(themes): restore light / dark preferences"
date: 2026-06-17
area: "themes"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/core/component/ContextMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
  - "js/app/packages/theme/components/ThemeChipPill.tsx"
  - "js/app/packages/theme/components/ThemeChips.tsx"
  - "js/app/packages/theme/components/ThemeCrud.tsx"
  - "js/app/packages/theme/components/ThemeEditorBasic.tsx"
  - "js/app/packages/theme/components/ThemeTools.tsx"
  - "js/app/packages/theme/signals/themeSignals.ts"
  - "js/app/packages/theme/utils/themeUtils.ts"
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(themes): restore light / dark preferences

[#4151](https://github.com/macro-inc/macro/pull/4151), merged 2026-06-17.

## Symptom

The command menu lacked controls for choosing preferred light and dark themes.

## Root cause

_not recorded_

## Fix

Restore default light and dark theme commands in `GlobalHotkeys.tsx` and expose those preferences in `settings/Appearance.tsx`. Connect the UI to the light and dark theme signals and the match-system preference.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
