---
pr: 486
title: "fix(email-compose): say a cancelled schedule was cancelled when its draft cannot be restored"
date: 2026-12-09
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/core/thrown-kind.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/queries/unschedule.ts"
  - "apps/web/src/features/email-compose/queries/unschedule.test.ts"
  - "apps/web/src/lib/queries/email/cancel-server-send.ts"
  - "apps/web/src/lib/queries/email/cancel-server-send.test.ts"
severity: user-facing
source: written
---

# fix(email-compose): say a cancelled schedule was cancelled when its draft cannot be restored

[#486](https://github.com/macro-inc/macro-internal/pull/486).

## Symptom

**Cancel schedule** in the composer, or **Undo** on the **Email scheduled** notice, could say "Failed to cancel schedule" or "Failed to undo scheduled send" when the service had already cancelled the schedule. The email was not going out, and the draft was kept, but the composer stayed locked as if it were still scheduled.

## Root cause

Cancelling a schedule has two steps. First the service cancels it (the local send journal or a server-held send). Then this device restores its working copy of the draft. Both cancel paths threw on a failure in either step, and the schedule primitive treated any throw as "the cancellation may not have happened". It then re-read the draft's lifecycle and reported a failure unless that read came back fresh and said editing. A failure in the local restore step, after the service had confirmed, therefore turned into a failed cancellation whenever the lifecycle read failed or was stale. For a server-held send, the restore failure was also thrown as a raw error, so the composer could not tell it apart from a refused cancellation. Neither path recorded which step failed.

## Fix

`delivery.unschedule` resolves `{ draftRestored: false, cause }` when the service confirmed the cancellation and only the local restore failed (`queries/unschedule.ts` translates `EmailSendDraftNotRestored`, which the server-held cancel now throws too). The schedule primitive then finishes as a confirmed cancellation. **Cancel schedule** unlocks the composer with the text it holds, as it does after any confirmed cancel. **Undo** still reopens the draft and says "Schedule cancelled, but the draft could not be reopened. Check Drafts." only if that reopen fails as well. A failure before or during the cancellation keeps the failure message. The server-held cancel refreshes its list before throwing, so the cancelled attempt stops locking the composer at once. The `email.schedule.cancel` and `email.schedule.undo` spans record the outcome, the first failing step and the kind of value thrown, with an event for each failure, and failed outcomes mark the span with an error built from the step and the kind only.

## How it was found

While fixing [#446](https://github.com/macro-inc/macro-internal/pull/446), which made Undo after Send judge its outcome from the service's cancellation instead of from whether a later step threw. The scheduled-send cancel paths had the same shape: the restore step's failure reached the same catch as a failed cancellation.

## Prevention

`send-schedule.test.ts` fails if **Cancel schedule**, in a standalone or reply composer, reports a failure or stays locked after a confirmed cancellation whose draft was not restored, or if **Undo** skips reopening the draft or reports a failure in that case. `cancel-server-send.test.ts` fails if a server-held cancellation whose restore failed is thrown as anything but `EmailSendDraftNotRestored`, or if a refused cancellation is, and checks the list is refreshed either way. `unschedule.test.ts` covers the translation between them.

## Prior art

- [#446](https://github.com/macro-inc/macro-internal/pull/446) postmortems/2026/2026-12-09-pr446-stop-undo-on-a-phone-from-saying-a-cancelled-send-failed.md: the same rule for Undo after Send; added `EmailSendDraftNotRestored`, reused here for the schedule paths.
- [#4187](https://github.com/macro-inc/macro/pull/4187) postmortems/2026/2026-06-18-pr4187-shorten-send-toast-and-show-error-on-failed-undo.md: added the failure toast for Undo; the outcome must come from what the service did, not from whether the code path threw.
- [#6941](https://github.com/macro-inc/macro/pull/6941) postmortems/2026/2026-09-24-pr6941-make-scheduled-send-undo-cancel-and-send-paths.md: made the scheduled-send Undo, Cancel and Send paths consistent; this change keeps the two cancel paths answering the same way.
- [#8608](https://github.com/macro-inc/macro/pull/8608) postmortems/2026/2026-10-23-pr8608-keep-the-draft-generation-through-discard-saves.md: the draft generation that the cancel passes through and the restore resumes from.
- [#11379](https://github.com/macro-inc/macro/pull/11379) postmortems/2026/2026-11-19-pr11379-reopen-scheduled-replies-without-a-false-notice.md: reopening a scheduled reply without a false notice; the reopen after Undo is the step whose failure still says "Check Drafts".
- [#11405](https://github.com/macro-inc/macro/pull/11405) postmortems/2026/2026-11-19-pr11405-keep-undo-confirmation-after-draft-recovery.md: confirm from the cancellation, handle the draft separately.
