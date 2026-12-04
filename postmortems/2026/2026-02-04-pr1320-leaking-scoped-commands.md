---
pr: 1320
title: "fix(hotkeys): leaking scoped commands"
date: 2026-02-04
area: "hotkeys"
crates: []
paths:
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/utils.test.ts"
  - "js/app/packages/core/hotkey/utils.ts"
severity: user-facing
source: backfilled
---

# fix(hotkeys): leaking scoped commands

[#1320](https://github.com/macro-inc/macro/pull/1320), merged 2026-02-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

commands would infintely accumulate even when their hotkey scope was cleaned up. These commands would capture refs to detached dom nodes which in turn held references to data preventing it from being gc'd

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/hotkey/utils.test.ts`

## Prior art

_not recorded_
