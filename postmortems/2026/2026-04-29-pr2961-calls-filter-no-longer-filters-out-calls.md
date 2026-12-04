---
pr: 2961
title: "fix(search): calls filter no longer filters out calls"
date: 2026-04-29
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(search): calls filter no longer filters out calls

[#2961](https://github.com/macro-inc/macro/pull/2961), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The "Calls" filter in search was using `exclude: { callChannelId: [NIL_UUID] }`, which compiled to a `callf: !{ChannelId: NIL}` AST that filtered out calls. Replaced with `skipTargets: ['callf']` to match the "all of calls" preset.

also fixes email importance filter not working

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
