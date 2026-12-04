---
pr: 1612
title: "fix(toasts): Overwrite if recent, instead of dismissing"
date: 2026-02-20
area: "toasts"
crates: []
paths:
  - "js/app/packages/core/component/Toast/Toast.tsx"
severity: user-facing
source: backfilled
---

# fix(toasts): Overwrite if recent, instead of dismissing

[#1612](https://github.com/macro-inc/macro/pull/1612), merged 2026-02-20.

## Symptom

Previously, when a toast with the same message and type was triggered within the throttle window, it was silently suppressed — the duplicate toast was simply not shown. This meant users could miss updated or re-triggered feedback, and stale toasts would linger on screen with no refresh.

## Root cause

_not recorded_

## Fix

Instead of suppressing duplicate toasts, we now **dismiss the existing toast and immediately show a new one**. This gives the user fresh, up-to-date feedback every time an action occurs, even if the same toast was recently displayed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
