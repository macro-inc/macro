---
pr: 4768
title: "Fix(themes): add copy/edit buttons to theme chip pills in settings"
date: 2026-07-13
area: "themes"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "apps/web/src/features/theme/components/ThemeChipPill.tsx"
severity: user-facing
source: enriched
---

# Fix(themes): add copy/edit buttons to theme chip pills in settings

[#4768](https://github.com/macro-inc/macro/pull/4768), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Appearance settings add adjacent copy and edit controls for theme chips. `ThemeChipPill.tsx` truncates the label as the split narrows, and the settings styles update touch spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
