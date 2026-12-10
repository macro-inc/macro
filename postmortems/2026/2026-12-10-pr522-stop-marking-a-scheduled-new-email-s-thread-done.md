---
pr: 522
title: "fix(email-compose): stop marking a scheduled new email's thread done"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/tests/email-e2e/ways-send-toasts.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): stop marking a scheduled new email's thread done

[#522](https://github.com/macro-inc/macro-internal/pull/522).

## Symptom

After scheduling a new email and pressing **Undo** on "Email scheduled", the draft came back as expected, but a "Failed to restore thread to inbox" notice appeared too. It happened every time, on desktop and phone. Nothing had actually failed.

## Root cause

Scheduling a send marks its thread done, and Undo of the schedule puts the thread back in the inbox. `createEmailSendSchedule` took a `threadInInbox` option, described as "Scheduling marks the thread done only when this reports it in the inbox". Its code did the opposite when the option was missing and marked the thread done anyway. Only the reply composer passes the option.

The new-message composer only ever holds a new thread, or a thread made of drafts opened from a list. Such a thread is never in the inbox. Archiving it changed nothing, but the email service refuses to unarchive a thread with no received mail (`ThreadHasNoInboundMessages`). So the restore that Undo ran always failed, and the composer reported it.

Marking the thread done on schedule arrived in [#2018](https://github.com/macro-inc/macro/pull/2018) for both composers alike, with no stated reason. At the time, draft-only threads could still appear in Inbox. [#6941](https://github.com/macro-inc/macro/pull/6941) added the option and the restore on Undo, and kept the old default for callers that passed nothing.

## Fix

The schedule step marks the thread done only when `threadInInbox` reports it in the inbox. Replies pass `inbox_visible` and behave as before. A new email's thread is left alone, so Undo has nothing to restore.

## How it was found

A dev check of the change that made schedule Undo bring the draft back ([#486](https://github.com/macro-inc/macro-internal/pull/486)). Undo of a scheduled new email returned the draft on desktop and phone, and showed this notice both times. A dev trace showed the `SetEmailThreadArchived` mutation refused with "thread has no received messages and cannot be unarchived".

## Prevention

- In `send-schedule.test.ts`, "undoes a scheduled new message without returning its thread to the inbox" fails if scheduling a new email archives its thread, or if Undo shows a failure. Its fake refuses the unarchive, as the service does.
- "says when a scheduled reply could not mark its thread done" keeps the failure notice covered for replies.
- `ways-send-toasts.spec.ts` fails if scheduling a new email or undoing it sends a Done or Not done request, against the real service.

## Prior art

- [#5214](https://github.com/macro-inc/macro/pull/5214) postmortems/2026/2026-07-28-pr5214-stop-offering-mark-not-done-on-send-only-threads.md: the same refusal, reached through **Mark as not done** on a send-only thread. That fix stopped offering the action. This one stops making the change that would need undoing.
- [#8800](https://github.com/macro-inc/macro/pull/8800) postmortems/2026/2026-10-30-pr8800-keep-draft-only-and-sent-only-threads-out-of-the.md: draft-only and sent-only threads stay out of Inbox, through `has_received_mail`. That is why a new email's thread never needs marking done.
- [#251](https://github.com/macro-inc/macro-internal/pull/251) postmortems/2026/2026-12-09-pr251-keep-mail-sent-to-yourself-in-the-inbox.md: mail sent to yourself counts as received. A reply's `inbox_visible` and the service's unarchive check still agree, so the reply path can't hit this refusal.
- [#6941](https://github.com/macro-inc/macro/pull/6941) postmortems/2026/2026-09-24-pr6941-make-scheduled-send-undo-cancel-and-send-paths.md: added `threadInInbox` and the restore on Undo. Its default of "in the inbox" is what this change removes.
- [#4187](https://github.com/macro-inc/macro/pull/4187) postmortems/2026/2026-06-18-pr4187-shorten-send-toast-and-show-error-on-failed-undo.md: a failed Undo step must be reported. The restore's failure notice stays for replies, where the restore can really fail.
