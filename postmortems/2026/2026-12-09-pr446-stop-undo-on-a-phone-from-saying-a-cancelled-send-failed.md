---
pr: 446
title: "fix(email-compose): stop Undo on a phone from saying a cancelled send failed"
date: 2026-12-09
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/undo-send.test.ts"
  - "apps/web/src/features/email-compose/undo-send.ts"
  - "apps/web/src/features/email-thread/views/mobile-email-compose.tsx"
  - "apps/web/src/features/ui-gallery/toast-inventory.tsx"
  - "apps/web/src/lib/queries/email/send-queue.test.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "apps/web/tests/email-e2e/send-undo.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): stop Undo on a phone from saying a cancelled send failed

[#446](https://github.com/macro-inc/macro-internal/pull/446).

## Symptom

In the iPhone app, Undo on a just-sent reply showed "Failed to undo send", and a full-screen composer opened behind the toast. The service had cancelled the send: it never went out, and the draft was back.

## Root cause

On a phone the reply composer lives in a non-keyed `<Show>` in `MobileEmailCompose`, which passed `replyingTo={() => info().replyingTo}` through the `<Show>`'s narrowed accessor. Send closes that composer. After the service confirmed the cancellation and the draft was restored locally, Undo's `onUndone` reopened the draft through the closed composer, whose `undoKey()` read that accessor. Solid throws a string (`Stale read from <Show>.`) for a narrowed accessor read after its condition turned false. `runQueuedUndoSend` treated every failure the same way: it showed "Failed to undo send" and logged `new Error('Failed to undo send')`, since the thrown value was not an `Error`. That made the log say nothing about where the failure came from.

## Fix

`MobileEmailCompose` hands the reply composer accessors over its `replyInfo` memo, which stay readable after the composer closes, and opens the phone composer only on a message. Undo now reports any failure after a confirmed cancellation as "Send cancelled" with "Your draft is in Drafts", because the service keeps the draft. A failed local restore is its own error (`EmailSendDraftNotRestored`). The confirmation poll keeps going through failed journal and status reads once the cancellation is saved. An `email.send.undo` span records the failing step and the kind of value thrown.

## How it was found

A user report from the iPhone app. The production log line (`Failed to undo send`, type `Error`, a two-frame stack) matched the branch for a thrown non-`Error` value. On dev at phone size, a non-pausing breakpoint in the deployed bundle caught the string `Stale read from <Show>.` thrown from `MobileEmailCompose`'s `replyingTo` through `undoKey` and `restoreAfterUndoSend`. It takes three things. The reply was saved as a draft before Send, since only then does Undo keep a snapshot to reopen by the reply's target. Undo comes after the service holds the send; an Undo while the send is still on the device cancels it locally. And the composer is still closed when `onUndone` runs. In the thread that is a race with the restored draft reopening the composer, which lost by about 120 ms on dev. From the inbox it always throws, because the thread's composer is gone. The first browser case typed and sent at once and passed without the fix.

## Prevention

`undo-send.test.ts` fails if a restore failure, or a reopen that throws a string, after a confirmed cancellation shows "Failed to undo send". `send-queue.test.ts` covers failed reads during the wait. The email browser suite's phone cases in `send-undo.spec.ts` reply from the dock, wait until the service holds the reply as a draft, send, and press Undo once the service holds the send. One stays in the thread and expects "Send cancelled" with the reply back as typed. The other goes to the inbox first and expects "Send cancelled" with the reply kept as a draft. Both expect nothing sent.

## Prior art

- [#4187](https://github.com/macro-inc/macro/pull/4187) postmortems/2026/2026-06-18-pr4187-shorten-send-toast-and-show-error-on-failed-undo.md: added the failure toast for Undo; Undo's outcome must come from what the service did, not from whether the code path threw.
- [#4456](https://github.com/macro-inc/macro/pull/4456) postmortems/2026/2026-07-06-pr4456-restore-compose-state-on-undo-send.md: reopening the composer after Undo lost its draft id; the reopen is where Undo breaks.
- [#5956](https://github.com/macro-inc/macro/pull/5956) postmortems/2026/2026-08-26-pr5956-make-undo-send-more-reliable.md: the undo claim that keeps a second click from undoing twice, kept held here once the send is cancelled.
- [#11405](https://github.com/macro-inc/macro/pull/11405) postmortems/2026/2026-11-19-pr11405-keep-undo-confirmation-after-draft-recovery.md: the cancellation receipt that confirms Undo after recovery restored the draft; the same rule (confirm from the cancellation, handle the draft separately) extended here to restore and reopen failures.
- [#13761](https://github.com/macro-inc/macro/pull/13761) postmortems/2026/2026-12-04-pr13761-finish-a-send-and-its-undo-when-the-tab-closes-mid-request.md: keeping a send and its Undo alive across a closed tab.
