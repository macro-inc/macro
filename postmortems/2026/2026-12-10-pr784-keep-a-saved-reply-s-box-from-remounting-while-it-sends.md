---
pr: 784
title: "fix(email-compose): keep a saved reply's box from remounting while it sends"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/undo-reopen.test.ts"
  - "apps/web/tests/email-e2e/thread-messages.spec.ts"
  - "apps/web/tests/email-e2e/ways-thread-phone.spec.ts"
  - "apps/web/tests/email-e2e/harness/thread.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email-compose): keep a saved reply's box from remounting while it sends

[#784](https://github.com/macro-inc/macro-internal/pull/784).

## Symptom

A saved reply sent without an edit, such as one reopened after a page load, closed twice. On Send the reply box disappeared, came back with the reply's text, then closed for good once the send was accepted. On dev it was back for 30 to 700 ms, under an open message and under a folded one. A reply typed just before Send closed once.

## Root cause

The thread's reply box mounts inside `<Show when={seedKey()} keyed>` in `ThreadReplyInput`, keyed by the draft's id and `updated_at`, so a newer copy of the draft remounts a box nobody has engaged. `sendEmail` saves the draft before it sends, and with the local send queue that save writes a working copy whose `updated_at` is the time of the save. The thread shows that copy in place of the server draft, so an unengaged box remounted mid-send: one frame without the box, then a new box seeded with the saved text, which stayed until the accepted send hid the draft. The touch composer remounted the same way inside its dialog. Scheduling, the send-time menu and Back already engaged the box for this reason; an immediate Send did not.

## Fix

`sendEmail` calls `onEngaged` once it has a draft to send, before the save, as the schedule path does. The box latches its seed key before any newer copy can reach it and stays the box the person pressed Send in until the send closes it. Refusals before the save leave the box unengaged.

## How it was found

The dev check for #729 recorded the reply box on every frame while sending replies: a saved reply came back 112–142 ms after Send under an open message and about 85 ms and 700 ms under a folded one, while a reply typed before Send closed once.

## Prevention

- `undo-reopen.test.ts`: sending a saved reply without an edit engages the box before the draft is saved. It fails on main, where nothing in the send path engages the box until a send is rejected.
- `thread-messages.spec.ts` (open and folded message) and `ways-thread-phone.spec.ts` (the Draft row's composer) record the reply box on every painted frame across the send with `watchElement` and expect one close, `[1, 0]`. With the fix reverted, all three recorded `[1, 0, 2, 0]`, the box coming back as a new element, 9 of 9 (Email end-to-end (browser) run 48649496540); with the fix they recorded one close (run 48649502451). The phone test watches the editor's shell, since Send makes the editor read-only at once.

## Prior art

- #593 (`2026-12-10-pr593-keep-a-saved-reply-s-box-through-its-schedule-and-undo.md`): the same remount on a schedule and its Undo; scheduling engages the box. Every composer action that writes a newer copy of an unedited draft must engage the box first.
- #610 (`2026-12-10-pr610-keep-a-reopened-reply-s-send-time-menu-open-while-its-draft-reloads.md`): the send-time menu engages the box when it opens, for the same reason.
- macro-inc/macro#13335 (`2026-12-03-pr13335-keep-a-reply-box-open-on-your-sent-reply-while.md`) and macro-inc/macro#11419 (`2026-11-19-pr11419-keep-sent-replies-out-of-the-draft-editor-after.md`): the card identity and send-lock omission around a sending reply, which keep the draft entry stable; the remount here came from the seed key, not from those.
- macro-inc/macro#9277 (`2026-10-31-pr9277-keep-a-closed-phone-reply-composer-closed-after.md`) and macro-inc/macro#1800 (`2026-03-05-pr1800-draft-re-appears-after-send.md`): a draft showing again after a send, from a draft effect and from a stale read.
