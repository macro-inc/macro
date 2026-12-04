---
pr: 1577
title: "fix: no focused entity on touch device"
date: 2026-02-19
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-soup-state.ts"
severity: user-facing
source: enriched
---

# fix: no focused entity on touch device

[#1577](https://github.com/macro-inc/macro/pull/1577), merged 2026-02-19.

## Symptom

Soup could assign a focused entity on touch devices.

## Root cause

`createSoupState` applied its focus logic without checking the input device.

## Fix

`create-soup-state.ts` exits the focus path early when `isTouchDevice()` returns true.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
