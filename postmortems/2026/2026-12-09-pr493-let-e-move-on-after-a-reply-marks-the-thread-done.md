---
pr: 493
title: "fix(email): let e move on after a reply marks the thread done"
date: 2026-12-09
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/block-email/EmailBlockAdapter.tsx"
  - "apps/web/src/features/block-email/util/emailHotkeys.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-thread/core/thread-keyboard.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): let e move on after a reply marks the thread done

[#493](https://github.com/macro-inc/macro-internal/pull/493).

## Symptom

After sending a reply from an inbox thread, pressing `e` to mark the email
done did nothing. It looked like the keyboard had stayed in the closed reply.

## Root cause

It was not focus. A plain Send of a reply to a thread in the inbox already
marks the thread done, silently, and stays on the thread (`sendEmail` in
`reply-composer.ts`). The thread's `e` hotkey ran only while the thread was
not done (`!isThreadDone()` in `emailHotkeys.ts`), and `archiveThread`
refuses a thread already out of the inbox, so `e` had nothing to do. Nothing
on screen said the send had marked the thread done.

## Fix

The thread state remembers the thread a reply sent from it marked done
(`archiveThreadAfterSend`). While that thread stays open and done, and the
host's list has an email to move to, `e` stays live (`canMarkDone`) and opens
the email Mark done would have opened, through the list's `markDone` with a
step that archives nothing. Opening another thread or the thread returning
to the inbox spends the mark. A Notifications preview keeps its old gate,
since its Mark done marks its row done. The Send button's tooltip reads
"Send and mark as done" when the send will mark the thread done; its
accessible name is unchanged.

## How it was found

User report, then code reading of the reply send and the thread's `e` path.

## Prevention

`email-thread-state.test.ts` checks that a thread marked done elsewhere
keeps `e` off, that after a send marks it done `e` is live and moves on
through the host list without archiving again, and that the thread
returning to the inbox spends the mark. No browser spec: the email
browser suite needs the full email stack, which was not run for this change.

## Prior art

- [#2334](https://github.com/macro-inc/macro/pull/2334): `e` in a thread goes through the list's mark-done, which is what advances; this keeps that path.
- [#14620](https://github.com/macro-inc/macro/pull/14620): in a preview, `e` hands the done to the host, which marks its row done; a preview keeps `e` off on a done thread so that row is not marked again.
- [#13335](https://github.com/macro-inc/macro/pull/13335): a sent reply's composer moved focus after it closed; the focus suspicion here pointed the same way but was not the cause.
