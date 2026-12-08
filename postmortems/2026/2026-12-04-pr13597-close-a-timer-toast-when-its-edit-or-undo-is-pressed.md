---
pr: 13597
title: "fix(time-tracking): close a timer toast when its Edit or Undo is pressed"
date: 2026-12-04
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(time-tracking): close a timer toast when its Edit or Undo is pressed

[#13597](https://github.com/macro-inc/macro/pull/13597), merged 2026-12-04.

## Symptom

On a phone, pressing Edit on the "Logged 1m" toast after stopping a timer opened
the Edit entry sheet, but the toast stayed on top of the sheet for about four
seconds and covered its Note field. On desktop it stayed beside the dialog.

## Root cause

The toast's Edit action in `timer-actions.ts` opened the dialog and left its
toast open. The shared Toast never closes a toast when one of its actions is
pressed, and phone transient toasts render above sheets, so the toast covered
the sheet until its timer ran out. The switch toast's Undo had the same gap.

## Fix

Keep each toast's id and call `toast.dismiss` first in Edit (the "Logged" toast,
from a stop or an over-limit choice) and in Undo (the switch toast), as the
task-created and moved-to-folder toasts do. The shared Toast is unchanged.

## How it was found

A dev walk of the timer at phone width with touch emulation.

## Prevention

`timer-actions.test.ts` asserts that pressing Edit dismisses its toast before
the entry dialog opens, and that Undo dismisses the switch toast. A toast action
that opens a dialog, sheet or view should dismiss its own toast first.

## Prior art

- [#9230](https://github.com/macro-inc/macro/pull/9230): the task-created toast
  had the same bug, an action that navigated without closing its toast; it was
  fixed by dismissing first, the pattern followed here.
- [#9265](https://github.com/macro-inc/macro/pull/9265): split the phone toast
  stacks so persistent prompts sit under sheets while transient toasts stay
  above them, which is why each transient toast's action must close its toast.
