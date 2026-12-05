---
pr: 2580
title: "fix: soup crashing safari at certain widths"
date: 2026-04-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/utils/createHeaderCollapser.ts"
severity: user-facing
source: enriched
---

# fix: soup crashing safari at certain widths

[#2580](https://github.com/macro-inc/macro/pull/2580), merged 2026-04-15.

## Symptom

Soup could crash at certain widths in Safari.

## Root cause

`createHeaderCollapser` reevaluated layout in resize-observer microtasks and could switch repeatedly near the collapse threshold.

## Fix

The resize observer schedules one evaluation per animation frame. `createHeaderCollapser.ts` adds a 2 px overflow tolerance and requires 12 px of extra space before expanding an item.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
