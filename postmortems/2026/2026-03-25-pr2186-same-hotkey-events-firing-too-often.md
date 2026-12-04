---
pr: 2186
title: "fix(analytics): same hotkey events firing too often"
date: 2026-03-25
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
severity: user-facing
source: enriched
---

# fix(analytics): same hotkey events firing too often

[#2186](https://github.com/macro-inc/macro/pull/2186), merged 2026-03-25.

## Symptom

Repeated presses of the same shortcut generated excessive `hotkey_use` analytics events.

## Root cause

The listener in `useHotkeyAnalytics` in `js/app/packages/app/component/GlobalHotkeys.tsx` tracked each invocation immediately.

## Fix

Track the pressed keys with the action and keep the last-fired key identity. Debounce repeated tracking with a 250 ms scheduler.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
