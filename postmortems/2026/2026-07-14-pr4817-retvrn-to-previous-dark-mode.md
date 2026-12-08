---
pr: 4817
title: "fix(themes): RETVRN to previous dark mode"
date: 2026-07-14
area: "themes"
crates:
  - "web"
paths:
  - "apps/web/src/features/theme/constants.ts"
severity: user-facing
source: enriched
---

# fix(themes): RETVRN to previous dark mode

[#4817](https://github.com/macro-inc/macro/pull/4817), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adjust the mobile `MACRO_DARK` theme in `apps/web/src/features/theme/constants.ts`. Reduce its depth and raise the lightness of the base and elevated surfaces.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
