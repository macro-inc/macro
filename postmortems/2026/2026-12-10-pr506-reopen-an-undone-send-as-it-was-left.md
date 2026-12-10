---
pr: 506
title: "fix(email-compose): reopen an undone send as it was left, with the cursor at the end of the note"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/undo-store.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/undo-reopen.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.test.ts"
  - "apps/web/tests/email-e2e/send-undo.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): reopen an undone send as it was left, with the cursor at the end of the note

[#506](https://github.com/macro-inc/macro-internal/pull/506).

## Symptom

After **Undo** on a sent email, the draft came back but not as the user had left it:

- On desktop, a reopened reply, forward or new message didn't take the keyboard. Typing and Ctrl/Cmd+Enter did nothing until the user clicked the body. A new message put the cursor in To.
- On phone and desktop, a forward, or a reply whose quote was folded, reopened with the forwarded or quoted message spelled out in the body.

## Root cause

Online sends go through the send queue. When the user presses Undo there, the queue restores the draft itself, then tells any composer that is still open, in "notify" mode. Sending had already closed the composer, so no one was told. The reply box that opened next loaded the restored draft as an ordinary saved reply. On desktop a saved reply that reappears doesn't take focus, which is right when the user steps through threads but wrong right after Undo. The new-message composer always focused To on mount, restored or not.

The fold had a separate cause. Every restore set the quote to shown whenever a quote was appended, an assumption #5956 made when it added the restore. The composer saved no record of the fold at Send. So both Undo paths unfolded forwards, on every device.

## Fix

The Undo snapshot now records whether the quote was folded. When no composer is open, a notify leaves a marker in the undo store. Every box of that reply or draft that opens within five seconds of Undo reads it, and a box that opens later still waits.

A box opened from the marker or from the legacy pending snapshot:

- starts with its fold from Send,
- counts as a restored send for focus,
- resumes in the body, a forward included,
- doesn't claim its draft before the user types. It can open before the restored draft reaches it, and must remount when that draft arrives; the remounted box reads the same marker.

Undo listeners do the same for a box that is still open, and a reload of the restored draft within the window keeps that fold. A failed send restores without taking the keyboard.

`resume()` cancels any queued forward focus on To, waits for the quote layout, puts the caret at the end of the note and focuses the editor. The caret commits together with the focus, so Lexical also moves the browser's caret. A note with nothing above the quote, or ending in an image or rule, gets an empty line to type on.

The new-message composer marks the draft when Undo shows it again. Once its editor has loaded, it puts the caret at the end of the body and doesn't focus To.

## How it was found

Two bug reports on Undo Send: on desktop, after r, typing, Ctrl+Enter and Undo, the restored reply ignored the keyboard until clicked; on a phone, an undone forward came back unfolded. Unit tests reproduced both on both Undo paths before the fix. They also showed that a new message lost the keyboard and that desktop forwards unfolded too.

## Prevention

`undo-reopen.test.ts` covers both Undo paths: the send queue's restore and the older pending snapshot. It fails if any of these happen:

- A reply, forward or new message reopened by Undo misses the editor focus.
- Its caret, in Lexical or in the browser, is not at the end of the note.
- A folded forward unfolds, or a shown quote folds.
- A box opened 60 seconds after Undo, or one whose send failed after the user moved on, takes the keyboard.
- A box Undo opens claims its draft before the user types, or one that remounts on the restored draft loses the cursor.
- An open box loses its fold or caret when the restored draft reloads before or after Undo.
- The caret lands inside the quote when nothing is above it, or when the note ends in a rule.

`reply-composer-focus.test.ts` fails if a queued or armed forward focus on To beats the resume. The browser cases in `send-undo.spec.ts` fail if, on a Gmail inbox, a reply, forward or new message after Undo needs a click before typing, or if a forward unfolds or takes the typing into its folded message.

## Prior art

- [#5956](https://github.com/macro-inc/macro/pull/5956) postmortems/2026/2026-08-26-pr5956-make-undo-send-more-reliable.md: added the restore that always showed an appended quote. The fold is now carried in the snapshot instead.
- [#11324](https://github.com/macro-inc/macro/pull/11324) postmortems/2026/2026-11-18-pr11324-preserve-a-newer-reply-when-undoing-a-send.md: the newer-reply check in the restore listener. It still runs first, and a kept newer reply neither refolds nor takes focus.
- [#12939](https://github.com/macro-inc/macro/pull/12939) postmortems/2026/2026-12-02-pr12939-keep-the-composer-s-shape-while-a-saved-draft.md: the saved-draft focus rule this change makes an exception to, right after Undo only.
- [#13438](https://github.com/macro-inc/macro/pull/13438) postmortems/2026/2026-12-04-pr13438-show-a-sent-reply-once-with-its-date-and-let-r.md: Send hands the keyboard to the sent card. Undo is the matching step that hands it back.
- [#13459](https://github.com/macro-inc/macro/pull/13459) postmortems/2026/2026-12-03-pr13459-keep-thread-keys-out-of-an-open-reply.md: queued focus is dropped once the user leaves. The resume keeps that check, through `suppressAutofocus` and the shared cancel.
- [#8390](https://github.com/macro-inc/macro/pull/8390) postmortems/2026/2026-10-20-pr8390-polish.md: phone replies and forwards use the full-screen composer, which shares this fold and focus code.
- [#446](https://github.com/macro-inc/macro-internal/pull/446) postmortems/2026/2026-12-09-pr446-stop-undo-on-a-phone-from-saying-a-cancelled-send-failed.md: the same Undo paths. It made their outcome come from the service, and the reopened box is what this change fixes.
