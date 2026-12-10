---
pr: 610
title: "fix(email-compose): keep a reopened reply's send-time menu open while its draft reloads"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/date-selector.tsx"
  - "apps/web/src/features/email-compose/components/email-date-selector.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-compose/components/date-selector.test.tsx"
  - "apps/web/tests/email-e2e/states-send1-phone.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): keep a reopened reply's send-time menu open while its draft reloads

[#610](https://github.com/macro-inc/macro-internal/pull/610).

## Symptom

On a phone, a saved reply reopened from the thread's Draft row while Undo was taking its schedule back closed its send-time menu by itself, about half a second after the user opened it, and the keyboard moved into the note. In CI it showed as the picker's Tomorrow option detaching mid-tap.

## Root cause

The thread's reply box mounts inside `<Show when={seedKey()} keyed>`, keyed by the draft's id and `updated_at`, so a newer copy of the draft remounts a box nobody has engaged (macro-inc/macro#13672). #593 engages the box that schedules. A box reopened from the Draft row while the unschedule is in flight is a new mount, and only an edit, a restore it ran itself, Back or dismissing the signature engaged it. Opening the send-time menu did not.

Undo's restore saves the draft back, which moves `updated_at`, and the thread reads the draft again. Whichever reached the box first remounted it under the open menu; the menu belonged to the old box and closed, and the new box took the keyboard.

Measured on main (Email end-to-end browser run 48514963651), with the reopened box's menu open: with the restore's save held, the menu stayed open until the save was answered and closed about 70 ms later; with the thread's re-read held instead, it closed within 300 ms, on the restore's save answer.

## Fix

The reply box's send-time menus engage the box when they open (`DateSelector` `onOpen`), as Back and dismissing the signature already do. A newer copy of the draft then leaves the box as it is. Enter on the menu's trigger had opened it without going through `onOpenChange`; it now does, so a keyboard open is reported as well.

## How it was found

The CI runs for #600: a phone e2e scheduling a reopened reply again failed on the picker's option detaching, and the first measurement for this task traced the remount to the restored draft reaching the box.

## Prevention

- `states-send1-phone.spec.ts`: a reply reopened from the Draft row while Undo takes its schedule back, with the restore held until its send-time menu is open, keeps the menu open after the restored draft and a thread read sent after it land, takes the time picked from it, and keeps the same note element. It fails 3 of 3 on main at the Tomorrow tap, its option gone with the remounted box (browser run 48524490355), and passes 3 of 3 with the fix, alongside the rest of states-send1-phone and states-send2-undo, each repeated three times (run 48524495447).
- `date-selector.test.tsx`: Enter on the trigger reports the menu opening, so a keyboard open engages the box too.

## Prior art

- #593 (`2026-12-10-pr593-keep-a-saved-reply-s-box-through-its-schedule-and-undo.md`): engaged the box that schedules, so the thread's reads can't reload it under the user after Undo. A box reopened during the Undo is a different box.
- macro-inc/macro#13672 (`2026-12-04-pr13672-show-an-agent-s-rewrite-in-a-reply-nobody-has-edited.md`): introduced reloading an unedited box on a newer draft; anything the user does before editing is exposed to it unless it engages.
- macro-inc/macro#13335 (`2026-12-03-pr13335-keep-a-reply-box-open-on-your-sent-reply-while.md`): a changed key remounted the reply box while a send settled. Keep a box's identity stable across what the user is doing.
- #550 (`2026-12-10-pr550-leave-the-keyboard-on-a-control-opened-right-after-undo.md`): keeps Undo's keyboard hand-off off a control the user opened; a remount bypasses it, since the new box has no record of what the user opened.
