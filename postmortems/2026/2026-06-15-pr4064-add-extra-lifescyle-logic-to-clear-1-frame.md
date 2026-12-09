---
pr: 4064
title: "fix(ui): add extra lifescyle logic to clear 1 frame lingering tooltips"
date: 2026-06-15
area: "ui"
crates: []
paths:
  - "js/app/packages/ui/components/Tooltip.tsx"
severity: user-facing
source: enriched
---

# fix(ui): add extra lifescyle logic to clear 1 frame lingering tooltips

[#4064](https://github.com/macro-inc/macro/pull/4064), merged 2026-06-15.

## Symptom

A tooltip could remain visible after its trigger disappeared.

## Root cause

`Tooltip.tsx` did not track trigger attachment or visibility while open.

## Fix

Track the tooltip's open state and trigger element. Check that the trigger remains mounted and has a rendered box, close it when those checks fail, and clear open state on cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3299](https://github.com/macro-inc/macro/pull/3299): Addressed tooltip portal behavior when hover targets mount and unmount.
