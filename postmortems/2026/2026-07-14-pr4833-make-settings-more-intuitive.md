---
pr: 4833
title: "fix(themes): make settings more intuitive"
date: 2026-07-14
area: "themes"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/theme/components/ThemeChipPill.tsx"
severity: user-facing
source: enriched
---

# fix(themes): make settings more intuitive

[#4833](https://github.com/macro-inc/macro/pull/4833), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

Appearance settings used inset tabs for theme mode and showed theme pill actions without tooltips.

## Fix

Rework the theme controls in `Appearance.tsx` around the system mode and display tooltips on the copy and edit actions. Give `ThemeChipPill.tsx` a label-width override for longer labels.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
