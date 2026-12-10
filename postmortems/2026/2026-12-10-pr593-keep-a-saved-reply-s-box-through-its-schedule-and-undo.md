---
pr: 593
title: "fix(email-compose): keep a saved reply's box through its schedule and Undo"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/undo-reopen.test.ts"
  - "apps/web/tests/email-e2e/states-send2-undo.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): keep a saved reply's box through its schedule and Undo

[#593](https://github.com/macro-inc/macro-internal/pull/593).

## Symptom

On dev, after **Undo** on a scheduled reply, the send-time picker the user had just opened closed by itself, or the keyboard left To for the end of the note. It happened 0.3 to 3.4 s after Undo, when dev's email service was slow. The dev walk of #550 found it: #550 had fixed the keyboard hand-off, and this was a different cause.

## Root cause

The thread's inline reply box mounts inside `<Show when={seedKey()} keyed>`. The seed key is the draft's id and `updated_at`, so a newer save of the draft from the server reloads the box. That is how #13672 shows an agent's rewrite in a reply nobody has edited. Once the box is engaged (`onEngaged`: an edit, a restore, an inbox switch), the key latches and later reads no longer reload it.

Scheduling did not engage the box. A saved reply opened and scheduled without an edit stayed unengaged. Scheduling and Undo each move the draft's `updated_at`, so the box reloaded each time a newer copy of the draft reached the thread:

- After Undo, the box only engages once the restore has saved the draft back, after a server round trip. On a slow service the thread's read lands first, the box remounts, and whatever the user opened in it closes. The new box then puts the caret at the end of the note.
- The schedule's own newer copy reloads the box before Undo, even with the thread's reads held, so the box on screen at Undo is a second one. The notice's Undo unlocks the first box, which is gone. The box on screen stays locked until the restored draft reaches it and reloads it again.

On CI the second case happened every time. With the thread's reads held from the schedule, the note on screen at Undo was a new element in all 8 runs on main, and in 2 of them it was still read-only.

## Fix

Pressing Schedule send in a reply box engages it, as an edit does. The thread's later reads only echo the schedule or its Undo, so the box stays the one the user scheduled from. The notice's Undo unlocks that box, and a read after Undo can't reload it under the user.

The first version of this fix engaged the box when Undo was pressed instead, on the send and the schedule notices. On CI, with the restore's save held, the box on screen stayed read-only after Undo in both tests (Email end-to-end run 48499058414). By the press it was already the second box, and the latch only kept that locked box on screen.

## How it was found

The dev walk of #550, with a probe that marked the reply's editor element at Undo and logged when a new one replaced it.

## Prevention

- `undo-reopen.test.ts`: a saved reply scheduled without an edit engages its box. It fails without the fix.
- `states-send2-undo.spec.ts`: a saved reply scheduled without an edit comes back editable after Undo.
- `states-send2-undo.spec.ts`: the thread's reads are held from the schedule until the user has opened the send-time picker or clicked To after Undo, and the restore's save is held after them. The box must stay the same element, with the picker open or To focused. Both fail on main, 8 of 8 (run 48500262402). With the fix they pass 3 of 3 each, with the related schedule and reply specs (run 48500266575).

## Prior art

- macro-inc/macro#13672 (`2026-12-04-pr13672-show-an-agent-s-rewrite-in-a-reply-nobody-has-edited.md`): it introduced reloading an unedited box on a newer draft. Anything that leaves the box unengaged is exposed to that reload.
- macro-inc/macro#11126 (`2026-11-17-pr11126-keep-a-schedule-s-notice-when-its-thread-reads-an.md`): a box remounted around a schedule mistook the read of its own schedule for an outside change. The same remount, reached the other way.
- macro-inc/macro#13335 (`2026-12-03-pr13335-keep-a-reply-box-open-on-your-sent-reply-while.md`): a changed key remounted the reply box while a send settled, and the old box took focus. Keep a box's identity stable across its own writes.
- #550 (`2026-12-10-pr550-leave-the-keyboard-on-a-control-opened-right-after-undo.md`): it stopped the hand-off from taking the keyboard back after Undo. It noted that a box remounting after Undo has no input history; this removes that remount for scheduled replies.
