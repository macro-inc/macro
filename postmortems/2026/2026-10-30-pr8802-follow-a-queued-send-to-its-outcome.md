---
pr: 8802
title: "fix(email-compose): follow a queued send to its outcome"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-outcome.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): follow a queued send to its outcome

[#8802](https://github.com/macro-inc/macro/pull/8802), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

The composers treated writing a send into the device outbox as a finished send. They said "Email sent" right away, offered Undo for a fixed 5 seconds from the click, and marked a replied thread done. The server keeps a send undoable until its own deadline, the `sendTime` it returns on acceptance. In dev that is about 10 seconds after acceptance. A send that later failed still read as sent. Its thread had already left the inbox, as an archive the user never asked for.

A From switch commits the move to the new inbox, then asks the host to show the moved thread. If that navigation threw, the switch reported a failed inbox change for a move that had already succeeded, and the new sender's save went unawaited.

Depends on #8798 and #8799. This branch includes their commits until they merge.

## Fix

```text
composer --sendMessage--> device outbox --dispatcher--> server
   |                           |               (sendTime = acceptance + undo delay)
   +--announceQueuedSend--watchSend

pending    "Sending…" with Undo
accepted   Undo until sendTime
sent       "Email sent"
failed     persistent failure; a reply's thread returns to Inbox
cancelled  a reply's thread returns to Inbox
```

`EmailDelivery.watchSend` reads the outbox row for one send attempt and reports its progress until the send is delivered, fails, is cancelled, or leaves the device. One notice primitive serves both composers. A reply reverses its mark-done through the same undo handle as the toast's Undo, including when marking done finishes after the failure.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-transfer-identity.test.ts`
- `apps/web/src/features/email-compose/primitives/send-outcome.test.ts`
- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`
- `apps/web/src/features/email-compose/queries/send-progress.test.ts`

## Prior art

_not recorded_
