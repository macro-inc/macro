---
pr: 3157
title: "fix(ui): preview button active state visible"
date: 2026-05-08
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
severity: user-facing
source: enriched
---

# fix(ui): preview button active state visible

[#3157](https://github.com/macro-inc/macro/pull/3157), merged 2026-05-08.

## Symptom

The Soup preview button's active state looked like its inactive state.

## Root cause

In `soup-filters-bar.tsx`, the active branch used `base`, which had a transparent background after the Button consolidation.

## Fix

Use the `active` variant when `soup.previewEntity()` exists. It supplies the accent background and border.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3106](https://github.com/macro-inc/macro/pull/3106): consolidated the button variants involved in the regression.
