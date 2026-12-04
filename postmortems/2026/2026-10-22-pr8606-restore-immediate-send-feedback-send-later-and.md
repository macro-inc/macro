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
source: enriched
---

# fix(email): restore immediate send feedback, Send Later, and the full-screen phone composer

[#8606](https://github.com/macro-inc/macro/pull/8606), merged 2026-10-22.

## Symptom

Immediate sends could show queue feedback and leave the sent message missing from its thread. Send Later could leave Scheduled empty, and the phone composer had dock and status-bar layout issues.

## Root cause

The optimistic projection skipped durable outbox sends, while Send Later incorrectly used the immediate outbox admission path and lost draft status.

## Fix

Project approved immediate sends from the outbox journal and refresh threads when delivery or cancellation changes the result. Schedule through the saved-draft REST flow. Update mobile insets and replace draft-saved flashes with in-composer failure feedback.

## How it was found

_not recorded_

## Prevention

Update queued status, undo, autosave and optimistic send coverage in `features/email-compose/queued-send-status.test.tsx`, `undo-send.test.ts`, `primitives/draft-autosave.test.ts` and `features/email-thread/primitives/optimistic-send.test.ts`.

## Prior art

- [#8386](https://github.com/macro-inc/macro/pull/8386): Durable outbox change that introduced these send and scheduling regressions.
