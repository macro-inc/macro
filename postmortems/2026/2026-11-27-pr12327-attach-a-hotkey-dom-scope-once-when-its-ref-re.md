---
pr: 12327
title: "fix(desktop): attach a hotkey DOM scope once when its ref re-runs"
date: 2026-11-27
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/dom-scope-reattach.test.tsx"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): attach a hotkey DOM scope once when its ref re-runs

[#12327](https://github.com/macro-inc/macro/pull/12327), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-43: Opening or closing the Email Save view dialog logs 'Attempting to attach create-saved-view hotkey scope, but the specified element already has a hotkey scope attached'

## Fix

Kobalte's tooltip trigger spreads its open state beside the ref, so Solid re-ran the + button's hotkey attach on the same element whenever the tooltip opened or closed, and the attach reported its own scope as a duplicate. The attach now treats an element that already carries its scope as a re-attach: it re-adds the focus listener and skips the parent linking and the error, while a different scope on the element is still reported.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-43-view-hotkey-scope/evidence/after-unit-test.log`: 2/2 pass; no error on re-run, the scope attribute is kept, and focus still activates the scope after the ref re-runs. Not re-run in the desktop build.
- **Checks:** `just check`, apps/web type-check, vitest on `src/lib/core/hotkey`, `src/components/view-shell`, `src/features/saved-views`, `src/features/email-view` (66 files, 783 tests)

## Prior art

_not recorded_
