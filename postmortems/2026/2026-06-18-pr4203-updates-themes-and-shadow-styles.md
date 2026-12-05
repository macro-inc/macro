---
pr: 4203
title: "fix(themes): updates themes and shadow styles"
date: 2026-06-18
area: "themes"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
  - "js/app/packages/theme/components/ThemeList.tsx"
  - "js/app/packages/theme/constants.ts"
severity: user-facing
source: enriched
---

# fix(themes): updates themes and shadow styles

[#4203](https://github.com/macro-inc/macro/pull/4203), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Switch the drop shadow to a fixed neutral color in `js/app/packages/app/index.css`. Use hover background tokens for rows in `ListEntity.tsx` and for unselected theme entries in `ThemeList.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
