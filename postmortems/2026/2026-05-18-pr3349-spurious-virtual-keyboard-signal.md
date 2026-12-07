---
pr: 3349
title: "fix(mobile): spurious virtual keyboard signal"
date: 2026-05-18
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
  - "js/app/packages/channel/Channel/create-inline-input-keyboard-handler.ts"
severity: user-facing
source: enriched
---

# fix(mobile): spurious virtual keyboard signal

[#3349](https://github.com/macro-inc/macro/pull/3349), merged 2026-05-18.

## Symptom

A mobile view could retain a keyboard-visible layout after returning to the app without an editable input focused.

## Root cause

`useAppSquishHandlers.ts` reset the virtual keyboard state through its existing handlers but had no visibility-change reset for that case.

## Fix

The hook extracts `resetVirtualKeyboardState` and calls it when the document becomes visible without an editable element focused. The reset clears the keyboard signals and CSS height values.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1029](https://github.com/macro-inc/macro/pull/1029): Introduced the mobile virtual-keyboard layout handling.
