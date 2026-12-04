---
pr: 8564
title: "fix(view-shell): keep a split's navigation open when it changes view"
date: 2026-10-22
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
severity: user-facing
source: backfilled
---

# fix(view-shell): keep a split's navigation open when it changes view

[#8564](https://github.com/macro-inc/macro/pull/8564), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A split other than the first opened every view with its sidebar collapsed, so switching that split from Home to Agents closed a sidebar the user had just opened. Each split now owns its sidebar visibility on `SplitPanelContext`, so the choice carries across the views the split shows; new splits still start collapsed, and the first split still follows the per-app preference.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.test.tsx`

## Prior art

_not recorded_
