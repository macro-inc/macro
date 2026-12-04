---
pr: 8608
title: "fix(email): keep the draft generation through discard, saves, REST reads, and schedule Undo"
date: 2026-10-23
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/lib/queries/email/graphql/compose.test.ts"
  - "apps/web/src/lib/queries/email/graphql/compose.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep the draft generation through discard, saves, REST reads, and schedule Undo

[#8608](https://github.com/macro-inc/macro/pull/8608), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

After sending an email and pressing Undo, the restored draft could not be edited ("Failed to save draft"), deleted ("Failed to delete draft"), or sent again ("Draft still syncing").

Outbox admission and confirmed cancellation each advance a draft's `draft_generation`, so a draft restored by Undo is never at generation 0. Several client paths sent no generation, or a stale one. The server rejected each as a version conflict, and the rejection latched autosave, which is what made Send refuse.

## Fix

An audit of every server write that compares the generation (GraphQL save and delete, REST delete, schedule, unschedule, attachment and forwarded-attachment edits, transfer, send) and every read that seeds it found four drops:

- **Foreground save** (`graphql/compose.ts`, used on REST-read threads) omitted `draftGeneration`, so every edit after an Undo failed. It now sends the composer's generation, like the queued save.
- **Discard** in both composers omitted it, so the REST delete went out at 0.
- **REST thread read** (`thread-source.ts`) dropped `draft_generation`. A draft opened without a local working copy seeded the composer at 0.
- **Scheduled toast Undo** read the live generation after the reply composer had reset to 0. The schedule now captures the generation it used.

Regression tests cover each one, and each fails without its fix. Every other generation write already carried the composer's value. A composer left open while the same draft is sent and undone elsewhere still keeps its old generation; its saves are rejected as stale by design and show Retry.

Verified in the browser against dev: send → Undo → keep editing saves; send → Undo → delete and send → Undo → send succeed; a draft stuck at server generation 4 deletes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`
- `apps/web/src/lib/queries/email/graphql/compose.test.ts`

## Prior art

_not recorded_
