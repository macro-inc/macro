---
pr: 542
title: "fix(crm): return focus to Pipeline actions when its dialogs close"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/pipeline-import.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/src/features/crm/views/return-focus.ts"
  - "apps/web/tests/functional/pipeline-actions-focus.spec.ts"
  - "apps/web/tests/functional/pipeline-actions-focus/fixture.tsx"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md"
severity: user-facing
source: written
---

# fix(crm): return focus to Pipeline actions when its dialogs close

[#542](https://github.com/macro-inc/macro-internal/pull/542), opened 2026-12-10.

## Symptom

On a pipeline page, choosing Import CSV or Trash pipeline from Pipeline actions
and then closing the dialog with Escape, Cancel or Close left keyboard focus on
`document.body`. The next Tab started at the top of the app, and the split's
shortcuts stayed off until a click in it. After a successful Trash, focus was
on the body of the Companies page the app returned to.

## Root cause

Both dialogs open from a signal, with no Kobalte `Dialog.Trigger`, so on close
Kobalte returns focus to the element that held it when the dialog opened. On
desktop that was the menu item, and on touch the actions sheet's button. Both
had unmounted by the time the dialog closed. Neither dialog passed
`onCloseAutoFocus`. Trash also unmounts the whole pipeline view, so no
control on that page survives it.

## Fix

`PipelineView` keeps a ref to its Pipeline actions button (the dropdown trigger
on desktop, the sheet button on touch). It passes one `onCloseAutoFocus` to the
trash `DeleteDialog` and to `PipelineImport`, which forwards it to its `Dialog`.
The handler focuses the first target still on the page and enabled: Pipeline
actions, then, on desktop only, the split panel that shows Companies after
Trash. Touch moves no focus to the landing page, as the split focus tracker
does for navigation. The handler is the `returnFocusTo` helper of the CRM stage
confirmations, moved from `crm-settings.tsx` to `views/return-focus.ts` so
both screens use one copy.

## How it was found

During the dev walk of #517 (the import preview and Trash wording), a keyboard
check of Pipeline actions at 1440x900 found focus on the page body after
Escape.

## Prevention

`apps/web/tests/functional/pipeline-actions-focus.spec.ts` mounts the real
`PipelineView` with in-memory sources inside a focusable split panel:

- On desktop it opens each dialog from the menu by keyboard. It asserts that
  Escape, Cancel and Close return focus to Pipeline actions, and that a
  successful Trash leaves focus on the split.
- At 390x844 with touch, it asserts the same return after Close and Cancel in
  dialogs opened from the actions sheet. It also asserts that Trash moves no
  focus onto the landing page once the drawer has finished closing.

The four return-focus tests fail without the fix. The touch Trash test fails if
the touch exception is removed.

## Prior art

- [#14774](https://github.com/macro-inc/macro/pull/14774)
  `postmortems/2026/2026-12-08-pr14774-return-focus-to-calendar-settings-menu-after-turn-off-confirmation.md`:
  the same bug. A confirmation opened from a menu item lost focus because the
  item unmounted with the menu. The fix returned it to the menu's trigger on
  desktop and phone.
- [#13735](https://github.com/macro-inc/macro/pull/13735)
  `postmortems/2026/2026-12-04-pr13735-return-focus-after-the-stage-confirmations-and-label-reset-s-confirm-reset.md`:
  this added `returnFocusTo`, which tries an ordered list of targets in
  `onCloseAutoFocus` and falls back when the opener is gone. This change reuses
  it.
- [#14449](https://github.com/macro-inc/macro/pull/14449)
  `postmortems/2026/2026-12-07-pr14449-give-the-keyboard-back-after-the-turn-off-confirmation.md`:
  a signal-opened dialog that remembers its opener on open still fails when the
  opener lives in a menu.
- [#13082](https://github.com/macro-inc/macro/pull/13082)
  `postmortems/2026/2026-12-02-pr13082-give-the-list-the-keyboard-back-after-remind-me.md`
  and [#13102](https://github.com/macro-inc/macro/pull/13102)
  `postmortems/2026/2026-12-02-pr13102-restore-list-keys-after-a-row-menu-s-editor-or.md`:
  dialogs opened from row menus need a restore target supplied by their owner.
- [#12772](https://github.com/macro-inc/macro/pull/12772)
  `postmortems/2026/2026-12-01-pr12772-let-any-held-merge-close-return-focus-document.md`:
  the CRM merge dialog focuses the split panel when the control that opened it
  is gone. This change does the same after Trash.
