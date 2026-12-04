---
pr: 1429
title: "fix(hotkey): new split hotkey not working"
date: 2026-02-09
area: "hotkey"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
severity: user-facing
source: backfilled
---

# fix(hotkey): new split hotkey not working

[#1429](https://github.com/macro-inc/macro/pull/1429), merged 2026-02-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The `openWithSplit` logic doesn't allow duplicate views by default and the hotkey was using `insertSplit` which uses `openWithSplit` underneath. This PR updates the hotkeys to use `openWithSplit` instead and pass `allowDuplicate`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
