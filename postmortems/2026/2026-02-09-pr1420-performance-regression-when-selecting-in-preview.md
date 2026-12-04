---
pr: 1420
title: "fix(soup): performance regression when selecting in preview mode"
date: 2026-02-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/create-soup-state.ts"
severity: user-facing
source: backfilled
---

# fix(soup): performance regression when selecting in preview mode

[#1420](https://github.com/macro-inc/macro/pull/1420), merged 2026-02-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This changes the way `peekOffset` was calculating the next position to not use `navigateBy` because it sets the focus signal which triggers any readers over and over again. Now, it just uses a helper to do the calculation

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
