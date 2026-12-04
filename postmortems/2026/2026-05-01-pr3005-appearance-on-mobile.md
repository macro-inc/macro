---
pr: 3005
title: "fix(ui): appearance on mobile"
date: 2026-05-01
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/theme/components/ThemeEditorBasic.tsx"
severity: user-facing
source: enriched
---

# fix(ui): appearance on mobile

[#3005](https://github.com/macro-inc/macro/pull/3005), merged 2026-05-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`Appearance.tsx` hides the advanced theme editor on mobile. `ThemeEditorBasic.tsx` reduces the preview height on mobile from 250 to 140 pixels.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2790](https://github.com/macro-inc/macro/pull/2790): Earlier fix to the mobile settings view containing Appearance.
