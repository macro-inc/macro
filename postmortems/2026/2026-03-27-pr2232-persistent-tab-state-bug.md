---
pr: 2232
title: "fix: persistent tab state bug"
date: 2026-03-27
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/utils.ts"
severity: user-facing
source: backfilled
---

# fix: persistent tab state bug

[#2232](https://github.com/macro-inc/macro/pull/2232), merged 2026-03-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We were running `batch()` inside the bare component, which was causing issue with effect timing. Moved state setting into an onMount for correct timing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
