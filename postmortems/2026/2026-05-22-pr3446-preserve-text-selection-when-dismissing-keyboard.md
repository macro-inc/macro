---
pr: 3446
title: "fix(mobile): preserve text selection when dismissing keyboard via ges\u2026"
date: 2026-05-22
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/mobile/SwipeDownDismissKeyboard.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): preserve text selection when dismissing keyboard via ges…

[#3446](https://github.com/macro-inc/macro/pull/3446), merged 2026-05-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

…ture

The iOS swipe-down gesture zone now skips dismissal when the user has text selected, since blurring would collapse the selection and close selection-anchored toolbars before the user can act on them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
