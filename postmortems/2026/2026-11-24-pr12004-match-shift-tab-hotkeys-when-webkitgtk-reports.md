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
source: enriched
---

# fix(desktop): match Shift+Tab hotkeys when WebKitGTK reports key 'Unidentified'

[#12004](https://github.com/macro-inc/macro/pull/12004), merged 2026-11-24.

## Symptom

Shift-Tab shortcuts for tab or category navigation did not fire in the Linux desktop app.

## Root cause

WebKitGTK reported `key` as `Unidentified` and `code` as `Tab`, but `normalizeEventKeyPress` only matched the key.

## Fix

Map that key and code combination to `tab` in `hotkey/utils.ts`. The Shift modifier can then produce the registered Shift-Tab shortcut.

## How it was found

A native key probe recorded the event, and the new tests reproduced the normalization and dispatch failures.

## Prevention

Add key normalization and real hotkey dispatch cases in `apps/web/src/lib/core/hotkey/utils.test.ts` and `hotkeys.test.ts`.

## Prior art

None found.
