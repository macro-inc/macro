---
pr: 12004
title: "fix(desktop): match Shift+Tab hotkeys when WebKitGTK reports key 'Unidentified'"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/hotkeys.test.ts"
  - "apps/web/src/lib/core/hotkey/utils.test.ts"
  - "apps/web/src/lib/core/hotkey/utils.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): match Shift+Tab hotkeys when WebKitGTK reports key 'Unidentified'

[#12004](https://github.com/macro-inc/macro/pull/12004), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-31: Shift+Tab shortcuts never fire on Linux: WebKitGTK reports Shift+Tab as key 'Unidentified'

## Fix

On Linux, Shift+Tab produces the ISO_Left_Tab keysym, which WebKitGTK reports as key 'Unidentified' (code 'Tab'), and `normalizeEventKeyPress` matched on `event.key` only, so no `shift+tab` hotkey (view tabs, command menu categories) could match. It now reads an 'Unidentified' key with code 'Tab' as `tab`.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-31/evidence/after-unit-test.txt`: all 36 hotkey tests pass, including the unit test (key 'Unidentified' + code 'Tab' resolves to `shift+tab`) and the hotkey-engine test (that keydown runs a registered `shift+tab` hotkey).
- **Checks:** `just check`, `bunx vitest run src/lib/core/hotkey/ src/components/view-shell/use-view-tab-hotkeys` (51 passed). Not re-run in the native Linux build; the tests use the exact event the native key probe recorded.

## Prior art

_not recorded_
