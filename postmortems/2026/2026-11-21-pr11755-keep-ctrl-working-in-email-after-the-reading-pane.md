---
pr: 11755
title: "fix(desktop): keep Ctrl+. working in Email after the reading pane opens"
date: 2026-11-21
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/eclipse-override.test.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep Ctrl+. working in Email after the reading pane opens

[#11755](https://github.com/macro-inc/macro/pull/11755), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-24: Ctrl+. (Toggle navigation) stops working in Email after Shift+V shows the reading pane

## Fix

Shift+V suspends the Email route, whose loading skeleton mounts a second view shell in the split; its Toggle navigation registration replaced the Email view's and removed it on unmount, leaving the shortcut with no command. A same-token override now only replaces earlier persistent registrations, so owner-bound ones are eclipsed and come back when the newer one is disposed.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-24/evidence/after.log`: same script, all six Ctrl+. checks pass (pane closed, open, and closed again); the `cmd+.` command stays registered through Shift+V.
- **Checks:** `just check`, new regression test in `eclipse-override.test.ts` (fails before the fix: `evidence/unit-before.log`), vitest for `lib/core/hotkey`, `components/view-shell`, `features/email-view`, `components/app/split-layout` (723 passed). Full web vitest: 3 failures; two fail identically on unmodified code (`compose-persistence`, `use-event-editor`) and `crm/architecture` passes when run alone.

## Prior art

_not recorded_
