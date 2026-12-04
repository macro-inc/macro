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
source: enriched
---

# fix(email): keep the draft generation through discard, saves, REST reads, and schedule Undo

[#8608](https://github.com/macro-inc/macro/pull/8608), merged 2026-10-23.

## Symptom

After undoing an email send, a restored draft could fail to save, delete, or send again.

## Root cause

Outbox admission and cancellation advanced `draft_generation`, but some composer paths sent a stale or absent value. The server's version conflict could latch autosave.

## Fix

Carry the current generation through composer writes and capture it for scheduling and Undo before the composer resets. Pass the generation to mutation paths that perform version checks.

## How it was found

_not recorded_

## Prevention

Updated generation coverage in `compose-persistence.test.ts`, `send-schedule.test.ts`, and `lib/queries/email/graphql/compose.test.ts`.

## Prior art

None found.
