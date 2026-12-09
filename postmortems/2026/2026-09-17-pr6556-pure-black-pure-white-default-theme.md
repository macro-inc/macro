---
pr: 6556
title: "fix(ios): pure black pure white default theme"
date: 2026-09-17
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/features/theme/themes/macro-dark.ts"
  - "apps/web/src/features/theme/themes/macro-light.ts"
severity: user-facing
source: enriched
---

# fix(ios): pure black pure white default theme

[#6556](https://github.com/macro-inc/macro/pull/6556), merged 2026-09-17.

## Symptom

Touch devices used the same panel background shade as desktop in both default themes.

## Root cause

`macro-dark.ts` and `macro-light.ts` always assigned `--color-surface-1` to the panel token.

## Fix

Choose the darkest surface token on touch in the dark theme and the lightest surface token in the light theme. Keep the existing desktop token in both theme definitions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
