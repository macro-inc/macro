---
pr: 550
title: "fix(email-compose): leave the keyboard on a control opened right after Undo"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.test.ts"
  - "apps/web/src/features/email-compose/primitives/undo-reopen.test.ts"
severity: user-facing
source: written
---

# fix(email-compose): leave the keyboard on a control opened right after Undo

[#550](https://github.com/macro-inc/macro-internal/pull/550).

## Symptom

After **Undo** on a scheduled or sent reply, a control the user opened right away, such as the send-time picker, closed by itself and the cursor jumped back into the note. On a phone the keyboard came back up over it.

The email browser suite caught it as an intermittent failure of `states-send1-reply.spec.ts` ("a forward to no one, a thread not marked done and a thread not put back say so"). The test schedules a reply, presses Undo, reopens the picker, and its click on **Tomorrow** found the option detached from the page. Main's browser runs failed this way from 02:17 UTC on 2026-12-10; repeated 20 times per inbox, the test failed 19 of 40 runs on main.

## Root cause

#506 made Undo hand the keyboard back to the note (`resumeUndoneSend`), 100 ms after the reply is restored. The restore waits for the server: the scheduled path first unschedules, then puts the draft back, about 300 ms in all. The box unlocks as soon as unschedule returns, so the picker can be opened before the hand-off is even queued. The hand-off only checked for input after it was queued, so it went ahead, focused the note, and the picker closed.

A logging build in CI showed it. Undo at 22908 ms; the picker clicked at 23012 ms; the hand-off queued when the draft came back, about 23180 ms; the note focused at 23284 ms; the **Tomorrow** option detached. The reply box was never remounted: its picker kept the same id throughout.

The same logs showed a second, older path. Writing the restored body (`setEditorStateFromHtml`, which forces a commit) let Lexical focus the note. Clearing the root leaves both Lexical's selection and the browser's caret at the start of the root, so Lexical's selection update sees them match and calls `rootElement.focus()`. In one run this happened 88 ms after the picker was clicked.

An earlier version of this PR made the hand-off yield only to input after it was queued, and the reload yield while the user was out of the note. That did not change the failure rate (21 of 40), because neither covered the time before the server answered.

## Fix

- The send and scheduled-send toasts record when Undo was pressed, and the restored snapshot carries it. The hand-off is dropped if, since then, the user clicked or tapped another control (anything that takes focus) or pressed `Tab` or `Escape`, or did anything before it lands. A press on plain content does not count, so the second press of a double-clicked Undo, which lands behind the closing notice, still gets the keyboard back.
- The reload's 5-second window still starts when the box restores the reply, not at the press, so a slow server doesn't make the reload lose the fold and the caret.
- The restored body, both from Undo and from the reload of the restored draft, is written with `skip-dom-selection`, so writing it never moves the keyboard. Only the hand-off focuses the note.
- The reload hands the keyboard back only while the note holds focus, or when nothing holds it and the user hasn't left the note since Undo. Restoring disables the note, which blurs it, so a click back into the note still counts as staying.

Undo still hands the keyboard back when nothing intervenes, so typing and `Ctrl`/`Cmd`+`Enter` work without a click.

## How it was found

The email browser suite on main (runs 48455251235, 48458558455, 48463517924 and 48466647351), then a CI build that logged the composer's mounts, focus changes (with stacks) and hand-offs around Undo (run 48478185747).

## Prevention

- `undo-reopen.test.ts`: Undo on a sent and on a scheduled reply, with the server answering 300 ms later. If the picker is opened before it answers, the picker keeps the keyboard. With nothing clicked, or Undo pressed twice, the cursor comes back at the end. The picker cases fail on the earlier version of this PR; without the `skip-dom-selection` write, the scheduled case fails.
- `undo-reopen.test.ts`: a draft that reloads after an Undo the server answers 6 s later still gets its caret back.
- `undo-reopen.test.ts`, with a note that really takes focus: the user does nothing, keeps the note focused, or clicks back into it, and the reload puts the caret back at the end.
- `reply-composer-focus.test.ts`: a click into the note is input but not leaving it; a click on To or a `Tab` is both.
- The browser test was repeated 20 times per inbox before and after the fix (counts in the PR).

## Prior art

- #506 (`2026-12-10-pr506-reopen-an-undone-send-as-it-was-left.md`): it added the hand-off, timed from the restore instead of the Undo press. This fixes that regression.
- macro-inc/macro#13237 (`2026-12-03-pr13237-give-the-list-back-the-keyboard-after-undo-of-an.md`): after an Undo, focus moves only if the user hasn't moved elsewhere. The same rule now applies to the composer, counted from the press.
- macro-inc/macro#14274 (`2026-12-06-pr14274-focus-the-restored-row-after-trash-undo.md`): a focus deferred until a restore completes must check that nothing else took the keyboard meanwhile.
