---
pr: 10162
title: "fix(settings): open the theme editor for themes with gray colors"
date: 2026-11-09
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Appearance.test.tsx"
  - "apps/web/src/features/theme/components/ColorPickerPopover.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(settings): open the theme editor for themes with gray colors

[#10162](https://github.com/macro-inc/macro/pull/10162), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

In Settings → Appearance, the Edit theme (pencil) button did nothing. Its handler ran, but the inline theme editor threw while mounting: `TypeError: undefined not allowed for Chroma in oklch()`. Error tracking shows this error for many users over the past month.

Task: https://macro.com/app/task/01a1c1e3-4464-7ab1-b027-756978acc671

## Fix

```
hex gray (#f5f5f5) ──getOklch──▶ c = 4.996e-16
formatOklch ──▶ "oklch(0.97 4.996003610813204e-16 0deg / 1)"
new Color(string) ──▶ colorjs.io's number regex /^-?[\d.]+$/ rejects "4.99e-16" ──▶ throws
```

Since #8526, the default Macro Light and Macro Dark themes define their surfaces as hex grays. So editing either default theme, or a custom theme forked from one, always crashed the editor's color pickers.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Appearance.test.tsx`

## Prior art

_not recorded_
