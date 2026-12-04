---
pr: 11268
title: "fix(email-compose): open a sent new email by its server thread id"
date: 2026-11-18
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): open a sent new email by its server thread id

[#11268](https://github.com/macro-inc/macro/pull/11268), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Sending a new email right after writing it (for example, pasting the body and pressing Cmd+Enter) could land on the not-found page. The composer opened `/app/mail/<thread>` with the thread handle it minted for the draft. The server mints its own thread id and only maps the handle internally, so a thread read by the handle returns NOT_FOUND. The local cache can resolve the handle only after the draft's first save was queued, which autosave does 500 ms after the last edit. A send inside that window opened the not-found page from every entry point (Mail **New**, **Create → Email**, Cmd+K), on desktop and phone, sometimes after a brief flash of the thread from the local working copy.

## Fix

The composer now distinguishes a server-confirmed thread id from its own unconfirmed handle:

```
Send ─┬─ draft ids confirmed by the server, or the outbox already has the server's thread id
      │      → open the thread now (unchanged)
      └─ only the composer's handle
             → watch the outbox until the server accepts the send and records
               its thread id (resolvedThreadId), then open that thread
```

While it waits, the composer stays locked with the existing **Sending… / Undo** notice. Undo pauses the wait: a restored draft cancels the navigation, and an undo that comes too late to stop the send resumes it. An accepted send with an unresolved cancellation keeps its thread closed until the provider confirms delivery. Closing the composer stops the wait, and a send that settles after the composer closed opens no thread.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts`
- `apps/web/src/features/email-compose/queries/send-progress.test.ts`

## Prior art

_not recorded_
