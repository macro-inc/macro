---
pr: 8606
title: "fix(email): restore immediate send feedback, Send Later, and the full-screen phone composer"
date: 2026-10-22
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/draft-sync-status.test.tsx"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/components/mobile-compose-actions.tsx"
  - "apps/web/src/features/email-compose/components/mobile-reply-toolbar.tsx"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-autosave.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-autosave.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/queued-send-status.test.tsx"
  - "apps/web/src/features/email-compose/queued-send-status.tsx"
  - "apps/web/src/features/email-compose/undo-send.test.ts"
  - "apps/web/src/features/email-compose/undo-send.ts"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.test.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.ts"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): restore immediate send feedback, Send Later, and the full-screen phone composer

[#8606](https://github.com/macro-inc/macro/pull/8606), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The durable outbox (#8386) regressed several composer flows:

- Online sends toasted "Email queued to send", left "Accepted by server" rows above the thread, and no longer showed the sent message in the thread straight away. The optimistic projection skipped every outbox send, and a new email's thread never had the composer's in-memory entry anyway.
- Offline sends left the user on the email, and the "Queued on this device" panel sat under the phone's status bar.
- Undo after the dispatcher had submitted gave up with "Cancellation pending". When the cancel landed, the open thread still showed the message as sent next to the restored draft until a reload.
- Send Later went through the outbox. Admission makes the message non-draft, so the Scheduled view (which lists scheduled drafts) was always empty and the composer reported "Email sent".

Separately, the phone composer's surface stopped above the navigation dock, and "Draft saved" kept flashing in the toolbar and mobile header chrome.

## Fix

Thread surfaces now project approved immediate sends from the outbox journal instead of a per-surface memory, so a new email's thread shows its message too:

```
outbox journal ──outgoing()──▶ createOptimisticThreadSend ──▶ thread read + sent messages
                                 │ delivered     → read the thread
                                 └ left undelivered (Undo/failure) → read the thread
```

Send Later goes back to saving the draft and scheduling it through the REST endpoint, as before #8386.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/components/draft-sync-status.test.tsx`
- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-autosave.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts`
- `apps/web/src/features/email-compose/queued-send-status.test.tsx`
- `apps/web/src/features/email-compose/undo-send.test.ts`
- `apps/web/src/features/email-thread/primitives/optimistic-send.test.ts`

## Prior art

_not recorded_
