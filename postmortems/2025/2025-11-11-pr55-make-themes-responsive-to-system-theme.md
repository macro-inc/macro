---
pr: 55
title: "fix: make themes responsive to system theme"
date: 2025-11-11
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/block-theme/constants.ts"
  - "js/app/packages/block-theme/signals/themeSignals.ts"
  - "js/app/packages/block-theme/utils/themeUtils.ts"
severity: user-facing
source: enriched
---

# fix: make themes responsive to system theme

[#55](https://github.com/macro-inc/macro/pull/55), merged 2025-11-11.

## Symptom

The app theme stayed fixed when the operating system switched between light and dark mode.

## Root cause

 `themeSignals.ts` defaulted theme matching to off and did not track changes to `prefers-color-scheme`. `Root.tsx` only applied the selected theme.

## Fix

 `themeSignals.ts` tracks the system color scheme, enables matching by default, and saves a theme for each mode. `Root.tsx` starts `systemThemeEffect` to apply the corresponding theme and runs `ensureMinimalThemeContrast` to fall back to a readable theme.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
