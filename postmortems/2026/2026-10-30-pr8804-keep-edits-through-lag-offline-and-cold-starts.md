---
pr: 8804
title: "fix(email-compose): keep edits through lag, offline and cold starts"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/package.json"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/primitives/compose-view-state.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/emptied-draft-delete.test.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/primitives/send-outcome.test.ts"
  - "apps/web/src/features/email-compose/views/compose-focus.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-layout.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-offline.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/outbox-session.test.ts"
  - "apps/web/src/lib/queries/email/outbox-session.ts"
  - "apps/web/src/lib/queries/email/queued-sends.test.ts"
  - "apps/web/src/lib/queries/email/queued-sends.ts"
  - "bun.lock"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/observability.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): keep edits through lag, offline and cold starts

[#8804](https://github.com/macro-inc/macro/pull/8804), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Slow requests, offline use and cold starts broke the email composer in five ways.

- Clearing a draft and then editing it during slow requests showed "This draft session is no longer active". The recipients were lost.
- Offline edits were saved on the device. Nothing said so.
- On a busy page, typing that reached Subject or the body moved into To.
- A compose opened from All inboxes started with Send and every field disabled. The From row stayed hidden until linked inboxes loaded.
- After Send, the thread briefly showed the draft and "Loading draft…".

The From switch, which moves a draft to another inbox, changed earlier in this stack and had no trace. A slow or failed switch could not be followed from the user's action to the transfer request.

Depends on #8798, #8799, #8802 and #8803. This branch includes their commits until they merge.

## Fix

Emptied drafts. `remove` publishes a promise for the delete in flight, and `save` waits for it. Then the save writes to the draft the delete left. That is a fresh draft on success and the same draft on failure. A delete that fails before it is queued returns the working copy to `dirty`, so later saves are accepted.

Offline status. The sync status shows "Saved on this device; waiting to sync" when the device looks offline and the server has not acknowledged the latest local revision. It is a status, not a failure, and has no action.

Mount focus. `RecipientSelector` records the focused element at mount. Its deferred focus is skipped if focus has since moved to another editable field.

Outbox snapshot. Every email surface reads one document-scoped snapshot of the send journal.

```text
sign-in
  setEmailOutboxSession
    setQueuedSendSession      reads the journal, clears it on account change

compose context        ─┐
thread compose context ─┼─ useQueuedEmailSends ── shared { intents, ready }
send status in lists   ─┘    the first observer starts the watcher and the 5 s poll

Send
  sendEmailQueued
    refresh                   the thread mounts with the send already present
```

From row. The composer exposes whether the accounts query is loading. The desktop From row stays rendered and busy, with a placeholder, until inboxes arrive. A draft that already names its sender shows that address.

From-switch trace. The browser's zone context is lost across native `await`, so each phase is parented explicitly.

```text
email.draft_transfer                 root, with opaque ids, attachment count and outcome
├─ email.draft_transfer.save         the save before the move; a retry skips it
└─ email.draft_transfer.request      committed by response or recovery
   ├─ http POST …/drafts/{id}/transfer          carries traceparent
   ├─ email.draft_transfer.recover   only after a failed or lost response
   │  └─ http POST …/draft-transfers/{id}/recover
   └─ email.draft_transfer.refresh   detached cache refresh; can end after the root
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-transfer.test.ts`
- `apps/web/src/features/email-compose/primitives/emptied-draft-delete.test.ts`
- `apps/web/src/features/email-compose/primitives/send-outcome.test.ts`
- `apps/web/src/features/email-compose/views/compose-focus.test.tsx`
- `apps/web/src/features/email-compose/views/compose-layout.test.tsx`
- `apps/web/src/features/email-compose/views/compose-offline.test.tsx`
- `apps/web/src/lib/queries/email/local-drafts.test.ts`
- `apps/web/src/lib/queries/email/outbox-session.test.ts`
- `apps/web/src/lib/queries/email/queued-sends.test.ts`

## Prior art

_not recorded_
