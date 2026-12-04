---
pr: 3157
title: "fix(ui): preview button active state visible"
date: 2026-05-08
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(ui): preview button active state visible

[#3157](https://github.com/macro-inc/macro/pull/3157), merged 2026-05-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The preview button's active state was indistinguishable from inactive after the Button variant consolidation in 605a221bb — `variant='base'` resolved to a transparent background. Switched the active branch to `variant='active'`, which provides the accent background/border.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
