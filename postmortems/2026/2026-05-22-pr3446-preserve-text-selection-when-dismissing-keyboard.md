---
pr: 3446
title: "fix(mobile): preserve text selection when dismissing keyboard via ges\u2026"
date: 2026-05-22
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/mobile/SwipeDownDismissKeyboard.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): preserve text selection when dismissing keyboard via ges…

[#3446](https://github.com/macro-inc/macro/pull/3446), merged 2026-05-22.

## Symptom

Swiping down to dismiss the iOS keyboard could collapse selected text and close its contextual toolbar.

## Root cause

The swipe handler in `SwipeDownDismissKeyboard.tsx` blurred the active element without checking for a selection.

## Fix

Add `hasTextSelection` to check text inputs, textareas and the window selection. Skip gesture dismissal when a nonempty selection is present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
