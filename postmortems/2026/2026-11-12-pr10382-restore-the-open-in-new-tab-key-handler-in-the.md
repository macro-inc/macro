---
pr: 10382
title: "fix(command): restore the open-in-new-tab key handler in the command menu"
date: 2026-11-12
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/act-on-current-selection.test.ts"
  - "apps/web/src/features/command/act-on-current-selection.ts"
severity: user-facing
source: backfilled
---

# fix(command): restore the open-in-new-tab key handler in the command menu

[#10382](https://github.com/macro-inc/macro/pull/10382), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The command menu's handler for opening the highlighted result in a new tab called `runWhenCurrent`, a helper that was removed, so the web app fails to typecheck on main.

## Fix

- The new-tab handler brings the debounced query up to date and acts in the same keypress, like the open and open-in-new-split handlers.
- The three handlers share one step, `actOnCurrentSelection`: flush the query, read the highlighted row, act on it, and report whether there was a row.
- A unit test presses each key within the query debounce and checks that the action is for the row matching the text on screen.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/act-on-current-selection.test.ts`

## Prior art

_not recorded_
