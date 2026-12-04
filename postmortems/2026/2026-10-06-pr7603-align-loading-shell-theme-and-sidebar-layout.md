---
pr: 7603
title: "fix(web): align loading shell theme and sidebar layout"
date: 2026-10-06
area: "web"
crates:
  - "web"
paths:
  - "apps/web/index.html"
  - "apps/web/src/features/theme/signals/themeSignals.ts"
  - "apps/web/src/features/theme/utils/__tests__/resolvedThemeColors.test.ts"
  - "apps/web/src/features/theme/utils/resolvedThemeColors.ts"
  - "apps/web/src/features/theme/utils/themeUtils.ts"
severity: user-facing
source: backfilled
---

# fix(web): align loading shell theme and sidebar layout

[#7603](https://github.com/macro-inc/macro/pull/7603), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Refreshing Home briefly showed a lighter background and a sidebar that shifted when the app loaded. Match the initial loading shell to the app's theme and sidebar geometry so that handoff stays visually stable.

## How it was found

_not recorded_

## Prevention

- 56 theme and boot-shell tests passed, including new coverage for semantic colors and light/dark defaults.
- TypeScript passed with an 8 GB Node heap; the default heap ran out of memory.
- `just check` passed.
- Compared loading and loaded screenshots in the browser at wide and narrow widths, and verified the shell before the app stylesheet loaded. Panel colors, sidebar widths, and first-row positions match.

## Prior art

_not recorded_
