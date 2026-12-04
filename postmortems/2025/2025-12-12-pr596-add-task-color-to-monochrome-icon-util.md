---
pr: 596
title: "fix(tasks): add task color to monochrome icon util"
date: 2025-12-12
area: "tasks"
crates: []
paths:
  - "js/app/packages/block-theme/signals/themeSignals.ts"
severity: user-facing
source: enriched
---

# fix(tasks): add task color to monochrome icon util

[#596](https://github.com/macro-inc/macro/pull/596), merged 2025-12-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`themeSignals.ts` now sets `--theme-task` from `--c0` in monochrome mode and from its own hue in color mode. The change also moves the code icon hue to 180.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
