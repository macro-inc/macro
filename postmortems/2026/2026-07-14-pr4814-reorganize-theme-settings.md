---
pr: 4814
title: "fix(themes): reorganize theme settings"
date: 2026-07-14
area: "themes"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/theme/components/ThemeEditor.tsx"
  - "apps/web/src/features/theme/signals/themeSignals.ts"
  - "apps/web/src/features/theme/utils/themeUtils.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(themes): reorganize theme settings

[#4814](https://github.com/macro-inc/macro/pull/4814), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

Theme selection used a boolean for automatic color scheme detection alongside the
separate light and dark theme selections.

## Fix

`apps/web/src/features/theme/signals/themeSignals.ts` stores an explicit light, dark, or
system mode and migrates the old preference.
`apps/web/src/features/settings/Appearance.tsx` reorganizes the selectors and uses an
inline `ThemeEditor`, and `GlobalHotkeys.tsx` toggles the new mode.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4768](https://github.com/macro-inc/macro/pull/4768): Also changes the theme selector actions in Appearance settings.
