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
source: enriched
---

# fix(web): align loading shell theme and sidebar layout

[#7603](https://github.com/macro-inc/macro/pull/7603), merged 2026-10-06.

## Symptom

Refreshing Home briefly showed a lighter background and a sidebar that shifted when loading finished.

## Root cause

The boot shell did not share all resolved theme colors or match the sidebar geometry, and it rendered before normal box sizing applied.

## Fix

Persist resolved colors for shell use and match the sidebar's controls, rows, and responsive widths in `apps/web/index.html`. Apply border-box sizing before app CSS loads.

## How it was found

Browser comparisons captured the shell and loaded layout at wide and narrow widths.

## Prevention

Expanded resolved color coverage in `theme/utils/__tests__/resolvedThemeColors.test.ts`.

## Prior art

None found.
