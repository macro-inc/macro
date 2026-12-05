---
pr: 13608
title: "fix(time-tracking): close the phone Time sheet when its timer starts or stops"
date: 2026-12-04
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/views/mobile/task-time-sheet.tsx"
  - "apps/web/src/features/time-tracking/browser-test/fixture.tsx"
  - "apps/web/src/features/time-tracking/browser-test/sheet.browser.e2e.ts"
  - "apps/web/AGENTS.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(time-tracking): close the phone Time sheet when its timer starts or stops

[#13608](https://github.com/macro-inc/macro/pull/13608), merged 2026-12-04.

## Symptom

On a phone, pressing Start timer or Stop and log in a task's Time sheet left the
sheet open. The toast that followed ("Logged 1m" with Edit, or the switch toast
with Undo) showed above the sheet, but the first tap on its action only closed
the sheet; the action needed a second tap.

## Root cause

`MobileDrawer` treats a tap outside an open sheet as a dismissal and swallows
the rest of that tap, so it never presses what lay outside. Phone transient
toasts render above sheets, so a tap on a toast's action counted as outside the
Time sheet: the sheet closed and the click never reached the action. The Time
sheet stayed open after its timer controls, unlike the phone title menu's Start
timer and Stop row, which closes its menu when pressed.

## Fix

The Time sheet closes itself when Start timer or Stop and log is pressed, after
starting the action, as the title menu does; with My week's Log time holding
the sheet, it asks its owner to close it. Nothing is open over the page when
the toast arrives, so its action takes the first tap. `MobileDrawer` and the
toast are unchanged, and the desktop Time popover keeps its behavior.

## How it was found

A dev walk of the timer at phone width with touch emulation, while checking
#13597.

## Prevention

The phone Time sheet's browser test now has a running timer and the toast
region: Start timer closes the sheet, and after Stop and log one tap on Edit in
the "Logged 1m" toast opens the entry. Without the fix the sheet stays open
and that tap only closes it. A phone sheet whose action answers with a toast
should close before the toast appears.

## Prior art

- [#8709](https://github.com/macro-inc/macro/pull/8709): added the swallow of
  a dismissing outside tap, which is what ate the toast tap; it stays, and the
  sheet closes before the tap instead.
- [#8839](https://github.com/macro-inc/macro/pull/8839): the swallow fires only
  when the tap really closed the sheet; a sheet left open under a tap target is
  meant to take that tap.
- [#9265](https://github.com/macro-inc/macro/pull/9265): keeps transient phone
  toasts above sheets, so a toast can sit over an open sheet in the first place.
- [#13597](https://github.com/macro-inc/macro/pull/13597): the same toasts'
  Edit and Undo now close their toast before acting; this fix makes the first
  tap reach them.
