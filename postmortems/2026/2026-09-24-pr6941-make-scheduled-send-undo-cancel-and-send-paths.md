---
pr: 6941
title: "fix(email): make scheduled send undo, cancel, and send paths consistent"
date: 2026-09-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-send-schedule.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
severity: user-facing
source: enriched
---

# fix(email): make scheduled send undo, cancel, and send paths consistent

[#6941](https://github.com/macro-inc/macro/pull/6941), merged 2026-09-24.

## Symptom

Scheduled email undo could reopen an empty composer. A local send could also be treated as an external delivery, with a misleading toast or duplicate draft.

## Root cause

The lifecycle observer reacted while submission was still pending. Scheduling did not save an undo snapshot and the thread composer could consume one intended for reopening.

## Fix

Defer lifecycle observations until submission settles. Save an undo snapshot when scheduling, consume it only on a draft-ID reopen, and refresh the thread after delivery changes from `compose-adapter.ts`.

## How it was found

The PR body records reproducing the undo, cancel, and send interactions in development.

## Prevention

Add or update `compose-persistence.test.ts`, `draft-session-scenarios.test.ts`, and `send-schedule.test.ts` under `apps/web/src/features/email-compose/primitives/`.

## Prior art

- [#6708](https://github.com/macro-inc/macro/pull/6708): introduced scheduled submission and management.
