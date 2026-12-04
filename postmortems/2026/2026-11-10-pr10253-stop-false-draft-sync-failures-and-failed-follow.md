---
pr: 10253
title: "fix(email): stop false draft sync failures and failed follow-up replies"
date: 2026-11-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.test.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.ts"
  - "apps/web/src/lib/queries/email/local-draft-entities.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/send-intent.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): stop false draft sync failures and failed follow-up replies

[#10253](https://github.com/macro-inc/macro/pull/10253), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Users see "Draft could not be synced" or "Failed to save draft" on mail that
was fine, and in one case a follow-up reply failed to send. Over the past week
the client queue logged 24 failed draft saves and discards. Three of the
causes below account for 19 of them; the first was never logged at all.

- **Every discard reports itself as a failure while it is in flight.** A user
  reported "Draft could not be synced / Discard could not be confirmed" at a
  moment when they had discarded two replies; every queued write in that tab
  committed and the server rejected nothing. Discarding marked the working
  copy `deleting` before the delete reached the mutation queue, and the
  composer banner treated "deleting, not yet admitted" as a failed discard.
  The window covers at least two cache worker round trips, so it is a flicker
  on a quiet tab and longer on a busy one. Emptying a reply takes the same
  path while the composer stays open.
- **A slow local check fails the write for good (11 of 24).** Queue admission
  reads local storage and is bounded at two seconds. One timeout rolled the
  mutation back with `LOCAL_RECOVERY_FAILED`, leaving a save marked failed or
  a discard marked unconfirmed until the user pressed Retry. It was logged on
  web, iOS and Android, each at least two seconds into admission.
- **A save that loses to its own send is reported as a failure (5 of 24).** A
  save already on the wire when the user presses Send is refused once the
  server admits the send (`INVALID`). The send carries the same content, but
  the client showed "Failed to save draft" and latched the copy as failed.
  Each of the five followed that client's own send by seconds.
- **A reply to your own message fails until that message is delivered (3 of
  24).** A thread shows an approved send as sent before the provider confirms
  it, so the next reply targets it while the server still holds it as a draft
  and refuses a reply to a draft (`INVALID`). The follow-up's draft could not
  save, and in one logged case its send failed while the first message was
  still being delivered.

Nothing recorded when a draft entered a state that needs Retry, so none of
this was visible without reading the queue's logs item by item.

## Fix

```text
discard, before
  discard ─▶ copy = deleting ───────────────▶ queue admits ─▶ server ─▶ copy removed
             (banner: "Discard could not be confirmed", edits refused)

discard, after
  discard ─▶ copy unchanged ────────────────▶ queue admits ─▶ copy = deleting ─▶ server ─▶ copy removed
             + deleteAttemptId                (same revision only)                 └▶ rejected: delete-failed (banner)
             └▶ edit, newer save or failed enqueue: request dropped, draft stays

reply to a message this device is still delivering
  first reply   ─▶ outbox ─▶ accepted ───────────────▶ delivered
  follow-up save ─▶ held off the queue ───────────────┴▶ saved
  follow-up send ─▶ outbox, not submitted ────────────┴▶ submitted
```

The working copy (IndexedDB) and the mutation queue (cache worker) are two
stores, so "the user asked to discard" and "the queue holds the delete" cannot
be written together. The request now waits beside the copy until the queue
admits it, which removes the state the banner misread.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/queries/email/draft-queue.test.ts`
- `apps/web/src/lib/queries/email/email-send-dispatcher.test.ts`
- `apps/web/src/lib/queries/email/local-drafts.test.ts`

## Prior art

_not recorded_
